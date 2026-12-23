//! What Search's results and RSS's articles have in common: a row of a thing that can be taken,
//! walked with the arrow keys, with one quiet button that speaks up in the row under the pointer
//! and in the chosen one, and that says when the thing is in the list already.

use gpui_kit::{
    App, Div, ElementId, FocusHandle, FontWeight, InteractiveElement as _, Keystroke,
    ParentElement as _,
    SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, div,
    prelude::FluentBuilder as _, px,
};

use crate::{
    api::Torrent,
    i18n::{L, longer, Lf, Lang, lang},
    theme::{self, KeyStop as _, Words as _, Palette, glyph},
    views::{
        dialogs::{glyph_el, press_shade, tip},
        have,
        rss::{trow},
    },
};

/// Which row of a list is chosen and which is under the pointer, each by its own key
/// (`viewport::line_key`), so that a new order or a new result does not move the choice.
pub struct Walk {
    pub focus: FocusHandle,
    pub on: Option<u64>,
    pub under: Option<u64>,
    /// The chosen row is brought into sight on the next frame.
    pub reveal: bool,
}

/// Where a key leads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Go {
    To(usize),
    /// Up from the first row: back to what stands over the list.
    Out,
}

impl Walk {
    pub fn new(cx: &mut App) -> Self {
        Self { focus: cx.focus_handle(), on: None, under: None, reveal: false }
    }

    /// The row speaks up: its button shows its words.
    pub fn lit(&self, key: u64) -> bool {
        self.on == Some(key) || self.under == Some(key)
    }

    pub fn choose(&mut self, key: u64) {
        self.on = Some(key);
        self.reveal = true;
    }

    /// The pointer came over the row or left it; true when that changed anything.
    pub fn hovered(&mut self, key: u64, over: bool) -> bool {
        let now = if over { Some(key) } else { self.under.filter(|k| *k != key) };
        std::mem::replace(&mut self.under, now) != now
    }
}

/// What a key asks of the list besides walking it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Act {
    /// Enter, and with Ctrl (⌘) without questions.
    Take { now: bool },
    /// The menu key, Shift+F10; ⌃↩ on a Mac, whose keyboards have neither.
    Menu,
    /// A Mac's own keys for the ends of a list.
    Step(&'static str),
}

pub fn act_of(k: &Keystroke, cx: &App) -> Option<Act> {
    let m = &k.modifiers;
    let mac = cfg!(target_os = "macos");
    match k.key.as_str() {
        "enter" if mac && m.control => Some(Act::Menu),
        "enter" if !m.shift && !m.alt => Some(Act::Take { now: m.secondary(cx) }),
        "menu" => Some(Act::Menu),
        "f10" if m.shift => Some(Act::Menu),
        "up" if mac && m.platform => Some(Act::Step("home")),
        "down" if mac && m.platform => Some(Act::Step("end")),
        _ => None,
    }
}

/// Where `key` leads from the row `now` of `n`, `page` rows being in sight; None: not a key of the
/// list's.
pub fn step(key: &str, now: Option<usize>, n: usize, page: usize) -> Option<Go> {
    let last = n.checked_sub(1)?;
    let page = page.max(1);
    Some(match (key, now) {
        ("up", Some(0)) => Go::Out,
        ("up" | "down", None) => Go::To(0),
        ("up", Some(i)) => Go::To(i - 1),
        ("down", Some(i)) => Go::To((i + 1).min(last)),
        ("home", _) => Go::To(0),
        ("end", _) => Go::To(last),
        ("pageup", i) => Go::To(i.unwrap_or(0).saturating_sub(page)),
        ("pagedown", i) => Go::To((i.unwrap_or(0) + page).min(last)),
        _ => return None,
    })
}

/// A row of the table: filled with the accent mark on its edge when it is chosen.
pub fn row(id: impl Into<ElementId>, on: bool, p: &Palette) -> Stateful<Div> {
    trow(id, p)
        .relative()
        .when(on, |d| {
            d.bg(theme::picked_bg(p))
                .child(div().absolute().left_0().top_0().bottom_0().w(px(2.)).bg(p.k))
        })
}

/// What the button of a row does.
#[derive(Clone, Copy)]
pub enum Take<'a> {
    Get,
    /// The source is fetching it.
    Getting,
    /// In the list: a press shows it there.
    Here(&'a Torrent),
    /// It was downloaded once and is not in the list any more.
    Again,
    /// There is only a web page to go to.
    Page,
}

/// The room the button needs with the longest of its words, at the text size in use.
pub fn take_width() -> f32 {
    // "Downloading · 100 %", «Скачать снова».
    let w = match lang() {
        Lang::Ru => 140.,
        _ => 156. * longer(&[("Download again", "Скачать снова"), ("Downloading", "Качается")]),
    };
    (w * theme::fs(12.).as_f32() / 12.).round()
}

/// The button of a row, at its right end. At rest it is its icon alone; `lit` it has its words and
/// its ground. The words come before the icon, which stands where it stood: nothing moves under
/// the pointer.
pub fn take(id: impl Into<SharedString>, what: Take, title: &str, lit: bool, p: &Palette) -> Stateful<Div> {
    let id: SharedString = id.into();
    let name = id.clone();
    let here = matches!(what, Take::Here(_));
    let busy = matches!(what, Take::Getting);
    let (g, words, said) = match what {
        Take::Get => (
            glyph::DOWNLOAD,
            L("Download", "Скачать").to_owned(),
            Lf!("Download {title}", "Скачать {title}"),
        ),
        Take::Getting => (
            glyph::DOWNLOAD,
            L("Getting\u{2026}", "Получаем\u{2026}").to_owned(),
            title.to_owned(),
        ),
        Take::Here(t) => (
            glyph::CHECK,
            have::words(t),
            Lf!("Show {name} in the list", "Показать в списке: {name}", name = t.name),
        ),
        Take::Again => (
            if lit { glyph::DOWNLOAD } else { glyph::CHECK },
            if lit { L("Download again", "Скачать снова") } else { L("Downloaded", "Скачано") }.to_owned(),
            Lf!("Download {title} again", "Скачать снова: {title}"),
        ),
        Take::Page => (
            glyph::OPEN,
            L("Open page", "Открыть").to_owned(),
            L(
                "The feed seems to give a web page here, not a torrent: it opens in your browser",
                "Похоже, лента даёт здесь веб-страницу, а не торрент: она откроется в браузере",
            )
            .to_owned(),
        ),
    };
    // Said without the pointer too: what is here already, what is on its way.
    let speaks = lit || !matches!(what, Take::Get | Take::Page);
    let (bg, fg) = match (lit && !here && !busy, p.dark) {
        (true, true) => (Some(p.k.opacity(theme::TINT)), p.k_text()),
        (true, false) => (Some(theme::mix(p.k, gpui_kit::white(), 0.13)), theme::mix(p.k, gpui_kit::black(), 0.75)),
        (false, _) if here || busy || matches!(what, Take::Again) => (None, p.text_2),
        (false, _) => (None, p.text_3),
    };
    let rest = bg.unwrap_or(gpui_kit::transparent_black());
    let hover = match (lit && !here && !busy, p.dark) {
        (true, true) => p.k.opacity(theme::TINT_HOVER),
        (true, false) => theme::mix(p.k, gpui_kit::white(), 0.22),
        _ => p.raise_2,
    };
    div()
        .id(id)
        .debug_selector(move || name.to_string())
        .flex_shrink_0()
        .h(px(28.))
        .px(px(8.))
        .rounded(theme::r(6.))
        .row(6.)
        .whitespace_nowrap()
        .text(12., 14.)
        .font_features(theme::tnum())
        .font_weight(if here { FontWeight::MEDIUM } else { FontWeight::SEMIBOLD })
        .bg(rest)
        .text_color(fg)
        .when(speaks, |d| d.child(words))
        .child(div().w(px(16.)).flex().justify_center().child(glyph_el(g, if g == glyph::CHECK { 12. } else { 16. })))
        .tooltip(tip(said))
        .when(!busy, |d| {
            let press = press_shade(rest, hover, p);
            let fg = if here { p.text } else { fg };
            d.cursor_pointer()
                .key_stop()
                .hover(move |s| s.bg(hover).text_color(fg))
                .active(move |s| s.bg(press))
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keys_walk_a_list_and_leave_it_upward() {
        assert_eq!(step("down", None, 5, 3), Some(Go::To(0)));
        assert_eq!(step("down", Some(4), 5, 3), Some(Go::To(4)), "the last row holds");
        assert_eq!(step("up", Some(2), 5, 3), Some(Go::To(1)));
        assert_eq!(step("up", Some(0), 5, 3), Some(Go::Out));
        assert_eq!(step("pagedown", Some(1), 5, 3), Some(Go::To(4)));
        assert_eq!(step("pageup", Some(1), 5, 3), Some(Go::To(0)));
        assert_eq!(step("end", None, 5, 3), Some(Go::To(4)));
        assert_eq!(step("a", Some(1), 5, 3), None);
        assert_eq!(step("down", None, 0, 3), None, "nothing to walk");
    }
}
