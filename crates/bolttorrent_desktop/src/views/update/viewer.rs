//! A picture of the news, large, over the news: it grows out of the picture that was pressed and
//! goes back into it. A film plays once and rests. ← and → step through the pictures, Esc or a
//! press anywhere beside it closes it.

use std::{cell::RefCell, collections::HashMap, rc::Rc};

use gpui_kit::{
    AnyElement, Bounds, Context, Corners, FocusHandle, FontWeight, InteractiveElement as _,
    IntoElement as _, KeyDownEvent, ParentElement as _, Pixels, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, point, prelude::FluentBuilder as _,
    px, size,
};

use crate::theme::Words as _;
use crate::{
    api::Picture,
    app::CloseTop,
    i18n::{L, Lf},
    motion::{self, Presence},
    theme::{self, Palette, size as sz},
    views::{
        dialogs::{icon_button, smoke_still, tip},
        smoke,
    },
};

use super::{
    film::{self, Film},
    news::NewsView,
    pictures::{self, Look},
    text,
};

/// The room for the words under the picture, and at the sides for the arrows.
const WORDS: f32 = 92.;
const SIDES: f32 = 76.;
const EDGE: f32 = 20.;
/// The pictures are drawn a thousand pixels wide: more than that only blurs them, less than this
/// is hardly larger than in the page.
const NATURAL: f32 = 1000.;
const LEAST: f32 = 700.;

/// Where the pictures of the page were drawn last, by their number.
pub type Spots = Rc<RefCell<HashMap<usize, Bounds<Pixels>>>>;

/// A picture that opens, with its words.
#[derive(Clone, PartialEq)]
pub struct Shot {
    pub picture: Picture,
    pub title: String,
    pub text: String,
}

pub struct Viewer {
    presence: Presence,
    open: bool,
    at: usize,
    film: Option<Film>,
    focus: FocusHandle,
    back: Option<FocusHandle>,
}

impl Viewer {
    pub fn new(cx: &mut Context<NewsView>) -> Self {
        Self {
            presence: Presence::default(),
            open: false,
            at: 0,
            film: None,
            focus: cx.focus_handle(),
            back: None,
        }
    }

    pub fn is_open(&self) -> bool {
        self.open
    }

    /// Gone at once, with the window it is over.
    pub fn shut(&mut self, cx: &mut gpui_kit::App) {
        self.open = false;
        self.presence = Presence::default();
        self.put_away(cx);
    }

    fn put_away(&mut self, cx: &mut gpui_kit::App) {
        if let Some(frame) = self.film.take().and_then(|f| f.frame) {
            cx.drop_image(frame, None);
        }
    }
}

impl NewsView {
    pub(super) fn open_picture(&mut self, at: usize, window: &mut Window, cx: &mut Context<Self>) {
        let v = &mut self.viewer;
        if !v.open {
            v.back = window.focused(cx);
        }
        v.open = true;
        let focus = v.focus.clone();
        window.focus(&focus, cx);
        self.show_picture(at, cx);
    }

    fn show_picture(&mut self, at: usize, cx: &mut Context<Self>) {
        self.viewer.at = at;
        self.viewer.put_away(cx);
        // By itself only where movement is welcome; the press on the picture plays it.
        if !cx.reduce_motion() {
            self.play_picture(cx);
        }
        cx.notify();
    }

    /// Plays the open picture from its beginning, if it is a film.
    fn play_picture(&mut self, cx: &mut Context<Self>) {
        let Some(shot) = self.shots.get(self.viewer.at) else {
            return;
        };
        let Some(path) = self.shelf.file(&shot.picture) else {
            return;
        };
        if self.films.contains(&shot.picture.sha256) {
            self.viewer.put_away(cx);
            self.viewer.film = Some(film::play(path, |v: &mut Self| v.viewer.film.as_mut(), cx));
            cx.notify();
        }
    }

    pub(super) fn close_picture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.viewer.open {
            return;
        }
        self.viewer.open = false;
        if let Some(back) = self.viewer.back.take() {
            window.focus(&back, cx);
        }
        cx.notify();
    }

    fn step_picture(&mut self, next: bool, cx: &mut Context<Self>) {
        let (n, at) = (self.shots.len(), self.viewer.at);
        if n > 1 {
            self.show_picture(if next { (at + 1) % n } else { (at + n - 1) % n }, cx);
        }
    }

    fn viewer_key(&mut self, e: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if e.keystroke.modifiers.modified() {
            return;
        }
        match e.keystroke.key.as_str() {
            "right" | "down" | "pagedown" => self.step_picture(true, cx),
            "left" | "up" | "pageup" => self.step_picture(false, cx),
            // The button that has the keys takes them itself.
            "space" | "enter" if self.viewer.focus.is_focused(window) => self.play_picture(cx),
            _ => return,
        }
        cx.stop_propagation();
    }

    /// Draws the picture over the news, on its way in, there, or on its way out.
    pub(super) fn draw_viewer(
        &mut self,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let open = self.viewer.open;
        let v = self.viewer.presence.tick(
            open,
            motion::PAGE,
            motion::DIALOG_OUT,
            window,
            cx,
        );
        let Some(v) = v else {
            self.viewer.put_away(cx);
            return None;
        };
        let at = self.viewer.at;
        let shot = self.shots.get(at).cloned()?;

        let vp = crate::chrome::room(window);
        let (vw, vh) = (vp.width.as_f32(), vp.height.as_f32());
        let top = sz::title_bar();
        let most = (NATURAL / window.scale_factor()).max(LEAST);
        let w = (vw - 2. * SIDES)
            .min((vh - top - 2. * EDGE - WORDS) * 1.5)
            .min(most)
            .max(240.)
            .round();
        let h = (w / 1.5).round();
        let place = Bounds::new(
            point(
                px(((vw - w) / 2.).round()),
                px((top + ((vh - top - h - WORDS) / 2.).max(EDGE)).round()),
            ),
            size(px(w), px(h)),
        );
        // From the picture on the page to its place here, and back. One that is scrolled out of
        // sight has nowhere to come from: it only fades.
        let spot = self.spots.borrow().get(&at).copied();
        let from = spot
            .filter(|b| self.scroll.bounds().intersects(b))
            .map(|b| Bounds::new(crate::chrome::inside(b.origin, window), b.size));
        let now = from.map_or(place, |f| {
            let mix = |a: Pixels, b: Pixels| a + (b - a) * v;
            Bounds::new(
                point(mix(f.origin.x, place.origin.x), mix(f.origin.y, place.origin.y)),
                size(mix(f.size.width, place.size.width), mix(f.size.height, place.size.height)),
            )
        });

        // A frame of the film, else the picture as large as here, else the one of the page.
        let playing = self.viewer.film.as_ref();
        let (frame, over) = (playing.and_then(|f| f.frame.clone()), playing.is_none_or(|f| f.over));
        let is_film = self.films.contains(&shot.picture.sha256);
        let image = frame.or_else(|| {
            match pictures::look(self, &shot.picture, pictures::device(w, h, window), cx) {
                Look::Here(still) => Some(still.image.clone()),
                _ => self.small.get(&shot.picture.sha256).cloned(),
            }
        });

        let live = open;
        // On the page it is a picture by itself; here its words hang on it and make one card of both.
        let r = theme::r(12.);
        let low = r * if from.is_some() { 1. - v } else { 0. };
        let corners = Corners { top_left: r, top_right: r, bottom_left: low, bottom_right: low };
        let picture = div()
            .named("news-large")
            .absolute()
            .left(now.origin.x)
            .top(now.origin.y)
            .w(now.size.width)
            .h(now.size.height)
            .rounded_t(r)
            .rounded_b(low)
            .bg(p.bg_2)
            .when(from.is_none(), |d| d.opacity(motion::lead(v)))
            .children(image.map(|i| pictures::paint(i, corners, p.line_2)))
            .when(is_film && over && live, |d| d.child(play_sign(true, p)))
            .when(live, |d| {
                d.occlude().when(is_film, |d| {
                    d.cursor_pointer().on_click(cx.listener(|this, _, _, cx| this.play_picture(cx)))
                })
            });

        let many = self.shots.len();
        let count = (many > 1).then(|| {
            let text = Lf!("{at} of {many}", "{at} из\u{a0}{many}", at = at + 1);
            div()
                .flex_shrink_0()
                .text_size(theme::fs(12.))
                .font_features(theme::tnum())
                .text_color(p.text_3)
                .child(text)
        });
        let words = div()
            .id("news-large-words")
            .absolute()
            .left(place.origin.x)
            .top(place.bottom())
            .w(place.size.width)
            .rounded_b(r)
            .bg(p.menu)
            .border_1()
            .border_t_0()
            .border_color(p.line_2)
            .px(px(18.))
            .pt(px(12.))
            .pb(px(14.))
            .opacity(motion::lead(v))
            .when(live, |d| d.occlude())
            .flex()
            .items_start()
            .gap(px(16.))
            .child(
                div()
                    .rest()
                    .col()
                    .gap(px(2.))
                    .child(
                        div()
                            .text(14., 20.)
                            .font_weight(FontWeight::SEMIBOLD)
                            .text_color(p.text)
                            .child(text::plain(&shot.title)),
                    )
                    .child(
                        div()
                            .text(12.5, 18.)
                            .child(text::styled(&shot.text, text::Ink { first: p.text_2, rest: p.text_2 })),
                    ),
            )
            .children(count);

        let arrow = |id: &'static str, icon: &'static str, next: bool, hint: &'static str| {
            let x = if next { place.right() + px(18.) } else { place.left() - px(18. + 40.) };
            div()
                .absolute()
                .left(x)
                .top(place.center().y - px(20.))
                .rounded_full()
                .bg(p.menu)
                .border_1()
                .border_color(p.line_2)
                .opacity(motion::lead(v))
                .child(
                    icon_button(
                        SharedString::from(id),
                        theme::svg_icon_inherit(icon, 20.),
                        38.,
                        38.,
                        19.,
                        p.text_2,
                        p.text,
                        p,
                    )
                    .when(live, |d| {
                        d.tooltip(tip(hint))
                            .on_click(cx.listener(move |this, _, _, cx| this.step_picture(next, cx)))
                    }),
                )
        };
        let arrows = (many > 1).then(|| {
            [
                arrow("news-large-before", "chevron-left", false, L("Previous (←)", "Предыдущая (←)")),
                arrow("news-large-next", "chevron-right", true, L("Next (→)", "Следующая (→)")),
            ]
        });

        let ground = if live {
            smoke("news-large", p)
                .child(
                    div()
                        .id("news-large-out")
                        .absolute()
                        .top(px(top))
                        .left_0()
                        .right_0()
                        .bottom_0()
                        .on_click(cx.listener(|this, _, window, cx| this.close_picture(window, cx))),
                )
                .into_any_element()
        } else {
            smoke_still(p).into_any_element()
        };
        let layer = div()
            .id("news-viewer")
            .cover()
            .child(div().cover().opacity(v).child(ground))
            .child(words)
            .children(arrows.into_iter().flatten())
            .child(picture);
        if !live {
            return Some(layer.into_any_element());
        }
        let focus = self.viewer.focus.clone();
        let layer = layer
            .track_focus(&focus)
            .on_action(cx.listener(|this, _: &CloseTop, window, cx| this.close_picture(window, cx)))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                this.viewer_key(e, window, cx);
            }));
        Some(
            gpui_kit::base::FocusTrapElement::focus_trap(layer, "news-viewer", &focus)
                .into_any_element(),
        )
    }
}

/// The mark of a film: small in the corner of a picture on the page, large in the middle of the
/// open one that waits for a press.
pub fn play_sign(large: bool, p: &Palette) -> gpui_kit::Div {
    let (side, icon) = if large { (56., 24.) } else { (26., 12.) };
    let disc = div()
        .size(px(side))
        .rounded_full()
        .bg(p.menu)
        .border_1()
        .border_color(p.line_2)
        .middle()
        .text_color(p.text)
        .child(theme::svg_icon_inherit_as("play", icon, true));
    let d = div().absolute();
    if large {
        d.top_0().left_0().size_full().middle().child(disc)
    } else {
        d.right(px(8.)).bottom(px(8.)).child(disc)
    }
}
