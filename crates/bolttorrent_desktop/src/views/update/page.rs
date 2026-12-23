//! The page of the news: the cover, the main things two in a row with their pictures, then every
//! change by its heading, then the versions that were skipped, quieter and without pictures.
//!
//! It is good with nothing to show too: a version without a cover has a low band with its name and
//! number drawn here, one without pictures its main things in words, and an old one, with a
//! paragraph for all its news, that paragraph.

use chrono::Datelike as _;
use gpui_kit::{
    AnyElement, App, Context, Corners, Div, FontWeight, Hsla, InteractiveElement as _, IntoElement as _,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, canvas, div,
    prelude::FluentBuilder as _, px,
};

use crate::{
    api::{Highlight, Picture, Section, VersionNews},
    brand,
    i18n::{L, Lf},
    motion,
    theme::{self, KeyStop as _, Words as _, Palette},
    views::{dialogs::tip, stats::month},
};

use super::{
    news::NewsView,
    pictures::{self, Look},
    text::{self, Ink, Read},
    viewer::play_sign,
};

/// Between the two columns of the main things, and between their rows.
const GUTTER: f32 = 20.;
const ROWS: f32 = 28.;
/// The covers are three times as wide as high, the pictures one and a half: drawn so for every
/// version so far (`docs/RELEASING.md`), and a box of another shape would cut the frames drawn
/// round them.
const COVER: f32 = 3.;
const PICTURE: f32 = 1.5;
/// How much of a cover's height one drawn here takes: less, there is less to see.
const LOW: f32 = 0.62;
/// The headings of the changes stand in a column of their own beside them.
const HEADINGS: f32 = 168.;
/// The longest line of a change: 60 to 75 characters at the size they are written in.
const MEASURE: f32 = 580.;
/// Narrower than this the headings stand over their changes, and the main things one under another.
const NARROW: f32 = 560.;

/// "22 December 2026" / "22 декабря 2026" of a version's day ("2026-12-22").
pub fn day(date: &str) -> Option<String> {
    let d = chrono::NaiveDate::parse_from_str(date.get(..10)?, "%Y-%m-%d").ok()?;
    // translators: A day with the whole name of its month and the year: "27 November 2026".
    Some(Lf!("{day}\u{a0}{year}", "{day}\u{a0}{year}", day = month::day_full(d), year = d.year()))
}

/// Nothing to read but one paragraph: a version from before the news had headings.
fn only_words(v: &VersionNews) -> Option<&str> {
    match (v.highlights.as_slice(), v.sections.as_slice()) {
        ([], [Section { items, .. }]) if items.len() == 1 => Some(&items[0]),
        _ => None,
    }
}

impl NewsView {
    /// The versions one under another in a column `w` px wide.
    pub(super) fn page(
        &mut self,
        versions: &[VersionNews],
        w: f32,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let mut page = div().w(px(w)).col();
        for (i, v) in versions.iter().enumerate() {
            page = page.child(if i == 0 {
                self.newest(v, w, p, window, cx)
            } else {
                skipped(v, w, p, &mut self.read)
            });
        }
        page
    }

    fn newest(
        &mut self,
        v: &VersionNews,
        w: f32,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        div()
            .col()
            .child(self.cover(v, w, p, window, cx))
            .children(self.main_things(&v.highlights, w, p, window, cx).map(|d| d.mt(px(24.))))
            .children(changes(v, w, p, &mut self.read))
    }

    fn cover(
        &mut self,
        v: &VersionNews,
        w: f32,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let h = (w / COVER).round();
        let Some(picture) = &v.cover else {
            return drawn_cover(v, (h * LOW).round(), p);
        };
        let look = pictures::look(self, picture, pictures::device(w, h, window), cx);
        // Its height is the picture's from the start; what could not be had is drawn in its place.
        match look {
            Look::Missing => drawn_cover(v, h, p),
            look => div()
                .debug_selector(|| "news-cover".into())
                .flex_shrink_0()
                .h(px(h))
                .rounded(theme::r(10.))
                .bg(p.bg_2)
                .children(self.shown("cover", &look, p, window, cx)),
        }
    }

    /// The picture, fading in when it came after its box.
    fn shown(
        &self,
        id: &str,
        look: &Look,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let there = matches!(look, Look::Here(_));
        let id = gpui_kit::SharedString::from(format!("news-in-{id}"));
        let v = motion::fade(window, cx, id, there, motion::PAGE);
        let Look::Here(still) = look else { return None };
        Some(
            div()
                .size_full()
                .opacity(v)
                .child(pictures::paint(still.image.clone(), Corners::all(theme::r(10.)), p.line))
                .into_any_element(),
        )
    }

    /// Two in a row; the last of an odd number has the row to itself, its words beside it.
    fn main_things(
        &mut self,
        things: &[Highlight],
        w: f32,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if things.is_empty() {
            return None;
        }
        // Not one of the pictures is here or will be: words alone, no row of empty boxes.
        let drawn = things
            .iter()
            .any(|t| t.picture.as_ref().is_some_and(|x| !self.shelf.missing(x)));
        let two = w >= NARROW;
        let col = if two { ((w - GUTTER) / 2.).floor() } else { w };
        let mut grid = div().col().gap(px(if drawn { ROWS } else { 20. }));
        let mut shot = 0;
        for pair in things.chunks(if two { 2 } else { 1 }) {
            let alone = two && pair.len() == 1;
            let mut row = div().flex().items_start().gap(px(GUTTER));
            for t in pair {
                let picture = drawn.then(|| {
                    let at = t.picture.as_ref().map(|_| shot);
                    shot += usize::from(at.is_some());
                    self.thing_picture(t.picture.as_ref(), at, col, p, window, cx)
                });
                let words = thing_words(t, p, &mut self.read);
                row = row.child(if alone && drawn {
                    div()
                        .w(px(w))
                        .flex()
                        .items_center()
                        .gap(px(GUTTER))
                        .children(picture)
                        .child(words.rest().px(px(4.)))
                } else {
                    let wide = if alone { w } else { col };
                    div()
                        .w(px(wide))
                        .flex_shrink_0()
                        .col()
                        .children(picture)
                        .child(words.px(px(2.)).when(drawn, |d| d.mt(px(12.))))
                });
            }
            grid = grid.child(row);
        }
        Some(grid)
    }

    /// `at`: its number among the pictures that open; None for a thing that has none.
    fn thing_picture(
        &mut self,
        picture: Option<&Picture>,
        at: Option<usize>,
        w: f32,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let h = (w / PICTURE).round();
        let ground = div().w(px(w)).h(px(h)).flex_shrink_0().rounded(theme::r(10.)).bg(p.raise);
        let look = picture.map_or(Look::Missing, |x| {
            pictures::look(self, x, pictures::device(w, h, window), cx)
        });
        let (Some(picture), Some(at)) = (picture, at) else {
            return quiet(ground, p).into_any_element();
        };
        if matches!(look, Look::Missing) {
            return quiet(ground, p).into_any_element();
        }
        let mut film = false;
        if let Look::Here(still) = &look {
            film = still.film;
            if film {
                self.films.insert(picture.sha256.clone());
            }
            self.small.insert(picture.sha256.clone(), still.image.clone());
        }
        let spots = self.spots.clone();
        let there = matches!(look, Look::Here(_));
        let group = gpui_kit::SharedString::from(format!("news-shot-{at}"));
        let veil = p.text;
        ground
            .id(group.clone())
            .group(group.clone())
            .debug_selector(move || format!("news-shot-{at}"))
            .relative()
            .children(self.shown(&at.to_string(), &look, p, window, cx))
            .child(
                canvas(
                    move |b, _, _| {
                        spots.borrow_mut().insert(at, b);
                    },
                    |_, _, _, _| {},
                )
                .cover(),
            )
            .when(film, |d| d.child(play_sign(false, p)))
            .when(there, |d| {
                d.cursor_pointer()
                    .key_stop()
                    // The pointer over it dims it a little: it opens.
                    .child(
                        div()
                            .cover()
                            .rounded(theme::r(10.))
                            .group_hover(group, move |s| s.bg(veil.opacity(0.06))),
                    )
                    .tooltip(tip(if film {
                        L("Watch it larger", "Посмотреть крупнее")
                    } else {
                        L("Show it larger", "Показать крупнее")
                    }))
                    .on_click(cx.listener(move |this, _, window, cx| this.open_picture(at, window, cx)))
            })
            .into_any_element()
    }
}

/// A box nothing came for: quiet, with the sign.
fn quiet(ground: Div, p: &Palette) -> Div {
    ground
        .middle()
        .child(brand::sign(28., p.faint))
}

fn thing_words(t: &Highlight, p: &Palette, read: &mut Read) -> Div {
    div()
        .col()
        .gap(px(4.))
        .child(
            div()
                .text(14.5, 20.)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text)
                .child(text::plain(&t.title)),
        )
        .child(
            div()
                .text(13., 19.)
                .child(read.styled(&t.text, Ink { first: p.text_2, rest: p.text_2 })),
        )
}

/// A cover drawn here, for a version that has none or whose picture could not be had: the name, the
/// number, what the version is about, and the bolt behind them.
fn drawn_cover(v: &VersionNews, h: f32, p: &Palette) -> Div {
    let number = v.version.strip_suffix(".0").unwrap_or(&v.version).to_owned();
    // In shares of the height, as the covers are laid out: a low one is the same drawing.
    let of = |share: f32| px((h * share).round());
    let tall = !v.tagline.is_empty();
    let figure = if tall { 0.36 } else { 0.42 };
    div()
        .debug_selector(|| "news-drawn-cover".into())
        .relative()
        .flex_shrink_0()
        .h(px(h))
        .rounded(theme::r(10.))
        .overflow_hidden()
        .bg(p.bg_2)
        .border_1()
        .border_color(p.line)
        .child(
            div()
                .absolute()
                .right(of(0.18))
                .top(of(0.12))
                .child(brand::sign(h * 0.76, p.text.opacity(0.07))),
        )
        .child(
            div()
                .size_full()
                .px(px(36.))
                .col()
                .justify_center()
                .gap(of(0.05))
                .child(brand::name((h * 0.055).clamp(10., 16.), p.text, p.k))
                .child(
                    div()
                        .font_family(theme::font_display())
                        .font_weight(FontWeight::BOLD)
                        .text_size(of(figure))
                        .line_height(of(figure * 1.02))
                        .text_color(p.k)
                        .child(number),
                )
                .when(tall, |d| {
                    d.child(
                        div()
                            .font_family(theme::font_display())
                            .font_weight(FontWeight::SEMIBOLD)
                            .text(20., 26.)
                            .text_color(p.text)
                            .child(v.tagline.clone()),
                    )
                }),
        )
}

/// A version nobody has told of: a build from source, or one so new that it knows nothing of itself.
pub fn untold(version: &str, w: f32, p: &Palette) -> Div {
    let nothing = VersionNews {
        version: version.to_owned(),
        date: String::new(),
        tagline: String::new(),
        cover: None,
        highlights: Vec::new(),
        sections: Vec::new(),
    };
    div()
        .w(px(w))
        .col()
        .child(drawn_cover(&nothing, (w / COVER * LOW).round(), p))
        .child(
            div()
                .mt(px(20.))
                .px(px(2.))
                .text(14., 22.)
                .text_color(p.text_2)
                .child(L(
                    "This build has no list of changes. The released versions tell of theirs on GitHub.",
                    "У\u{a0}этой сборки нет списка изменений. О\u{a0}выпущенных версиях рассказано на\u{a0}GitHub.",
                )),
        )
}

/// «Все изменения»: the headings beside their changes, or over them where it is narrow.
fn changes(v: &VersionNews, w: f32, p: &Palette, read: &mut Read) -> Option<Div> {
    if let Some(words) = only_words(v) {
        return Some(
            div()
                .mt(px(22.))
                .px(px(2.))
                .max_w(px(MEASURE + 40.))
                .text(14., 22.)
                .child(read.styled(words, Ink { first: p.text, rest: p.text_2 })),
        );
    }
    if v.sections.iter().all(|s| s.items.is_empty()) {
        return None;
    }
    // After the main things this is the whole list; alone it needs no name.
    let named = !v.highlights.is_empty();
    let headed = v.sections.iter().any(|s| !s.title.is_empty());
    let mut all = div().mt(px(if named { 40. } else { 24. })).col();
    if named {
        all = all.child(
            div()
                .px(px(2.))
                .mb(px(14.))
                .font_family(theme::font_display())
                .text(18., 24.)
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text)
                .child(L("All changes", "Все изменения")),
        );
    }
    let beside = headed && w >= NARROW;
    for (i, s) in v.sections.iter().filter(|s| !s.items.is_empty()).enumerate() {
        let heading = div()
            .text(13., 20.)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(p.text)
            .child(s.title.clone());
        let list = div()
            .rest()
            .max_w(px(MEASURE + 14.))
            .col()
            .gap(px(10.))
            .children(s.items.iter().map(|item| change(item, p, read)));
        let block = if beside {
            div()
                .flex()
                .gap(px(24.))
                .child(heading.w(px(HEADINGS)).flex_shrink_0())
                .child(list)
        } else {
            div()
                .col()
                .gap(px(8.))
                .when(!s.title.is_empty(), |d| d.child(heading))
                .child(list)
        };
        all = all.child(
            block
                .px(px(2.))
                .py(px(16.))
                .when(i > 0 || named, |d| d.border_t_1().border_color(p.line)),
        );
    }
    Some(all)
}

fn change(item: &str, p: &Palette, read: &mut Read) -> Div {
    div()
        .flex()
        .gap(px(10.))
        .child(dot(p.text_3))
        .child(
            div()
                .rest()
                .text(13., 20.)
                .child(read.styled(item, Ink { first: p.text, rest: p.text_2 })),
        )
}

fn dot(c: Hsla) -> Div {
    let line = theme::fs(20.).as_f32();
    div()
        .flex_shrink_0()
        .mt(px(((line - 4.) / 2.).round()))
        .size(px(4.))
        .rounded_full()
        .bg(c)
}

/// A version that came out in between: its number and day, its main things in words, its changes.
fn skipped(v: &VersionNews, w: f32, p: &Palette, read: &mut Read) -> Div {
    let two = w >= NARROW;
    let col = if two { ((w - GUTTER) / 2.).floor() } else { w };
    let mut things = div().mt(px(16.)).col().gap(px(16.));
    for pair in v.highlights.chunks(if two { 2 } else { 1 }) {
        things = things.child(
            div()
                .flex()
                .gap(px(GUTTER))
                .children(pair.iter().map(|t| thing_words(t, p, read).w(px(col)).px(px(2.)))),
        );
    }
    div()
        .mt(px(44.))
        .pt(px(28.))
        .border_t_1()
        .border_color(p.line_2)
        .col()
        .child(
            div()
                .px(px(2.))
                .flex()
                .items_baseline()
                .gap(px(10.))
                .child(
                    div()
                        .font_family(theme::font_display())
                        .text(22., 28.)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text)
                        .child(v.version.clone()),
                )
                .children(day(&v.date).map(|d| {
                    div().text_size(theme::fs(13.)).text_color(p.text_3).child(d)
                })),
        )
        .when(!v.highlights.is_empty(), |d| d.child(things))
        .children(changes(v, w, p, read).map(|c| if v.highlights.is_empty() { c.mt(px(4.)) } else { c }))
}

/// The height of a line of the page, for a step with the arrow keys.
pub fn line(_: &App) -> f32 {
    theme::fs(20.).as_f32() * 3.
}
