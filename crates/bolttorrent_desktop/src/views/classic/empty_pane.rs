//! Classic's details pane while the open network has no torrent (round 13, «Пустая Классика:
//! подсказки в панели»): instead of a line that promises details, the ways to add one, each with
//! the button that starts it (dragging needs none: «Добавить торрент» is in the list above).
//! Intake (and both networks): drag a .torrent, paste a link, Search, RSS. Air seeds files that
//! are already on the disk: drag a .torrent, paste a link, make a torrent of your own files.
//!
//! A wide pane shows them as cards in a row (the picked picture); a narrow one (the pane docked
//! on the right, a small window, a big text size) as a plain list, one under the other, so the
//! four still fit the pane's height. Nothing moves: they are simply there.

use gpui_kit::{
    AnyElement, Div, Entity, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, px,
};

use crate::theme::Words as _;
use crate::{
    api::Kind,
    i18n::L,
    model::AppModel,
    theme::{self, Palette},
};

use super::ui::{self, Btn};

/// What a way's button opens.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Open {
    /// The add dialog, asking for a link.
    Links,
    Search,
    Rss,
    /// «Create torrent».
    Create,
}

/// One way to add a torrent: its sign, what to do, how, and its button if it has one.
#[derive(Clone, Copy, Debug)]
pub struct Way {
    pub id: &'static str,
    pub icon: &'static str,
    pub title: &'static str,
    pub text: &'static str,
    pub go: Option<(&'static str, Open)>,
}

/// The ways to add a torrent to `kind`, in the order the pane shows them.
pub fn ways(kind: Kind) -> Vec<Way> {
    let drop = |text| Way {
        id: "cl-way-drop",
        icon: "file-down",
        title: L("Drop a .torrent", "Перетащите .torrent"),
        text,
        go: None,
    };
    let link = Way {
        id: "cl-way-link",
        icon: "link",
        title: L("Paste a link", "Вставьте ссылку"),
        text: L(
            "A magnet or a .torrent address: Ctrl+V right in the window",
            "Magnet или адрес .torrent\u{a0}— Ctrl+V прямо в\u{a0}окне",
        ),
        go: Some((L("Add by link…", "Добавить по ссылке…"), Open::Links)),
    };
    match kind {
        Kind::Intake => vec![
            drop(L(
                "Anywhere on the window, several at once too",
                "В любое место окна, можно несколько сразу",
            )),
            link,
            Way {
                id: "cl-way-search",
                icon: "telescope",
                title: L("Find it in Search", "Найдите в\u{a0}Поиске"),
                text: L(
                    "In the Internet Archive and on the sites you add",
                    "В\u{a0}Архиве Интернета и\u{a0}на\u{a0}сайтах, которые вы\u{a0}добавите",
                ),
                go: Some((L("Open Search", "Открыть Поиск"), Open::Search)),
            },
            Way {
                id: "cl-way-rss",
                icon: "rss",
                title: L("Subscribe to RSS", "Подпишитесь на\u{a0}RSS"),
                text: L(
                    "New episodes and releases download by themselves, by your rules",
                    "Новые серии и\u{a0}релизы скачаются сами по\u{a0}правилам",
                ),
                go: Some((L("Open RSS", "Открыть RSS"), Open::Rss)),
            },
        ],
        Kind::Air => vec![
            drop(L(
                "Then point to the folder with its files: Air seeds what is already on the disk",
                "И\u{a0}укажите папку с\u{a0}его файлами: через VPN раздаётся то, что уже лежит на\u{a0}диске",
            )),
            link,
            Way {
                id: "cl-way-create",
                icon: "file-plus",
                title: L("Seed your own files", "Раздайте свои файлы"),
                text: L(
                    "Make a .torrent of a folder or a file and seed it on Air",
                    "Сделайте .torrent из\u{a0}папки или файла и\u{a0}раздайте его через\u{a0}VPN",
                ),
                go: Some((L("Create .torrent…", "Создать .torrent…"), Open::Create)),
            },
        ],
    }
}

/// Opens what a way's button says.
fn open(m: &mut AppModel, what: Open, cx: &mut gpui_kit::Context<AppModel>) {
    match what {
        Open::Links => m.open_links(Some(String::new()), cx),
        Open::Search => m.open_search(true, cx),
        Open::Rss => m.open_rss(true, cx),
        Open::Create => m.open_create(true, cx),
    }
}

/// The narrowest a card may be before the pane shows rows instead, at 100 % text.
const CARD_MIN: f32 = 176.;
const GAP: f32 = 12.;

/// Cards in a row when the pane (`width` px) gives each its room; rows otherwise.
pub fn as_cards(n: usize, width: f32) -> bool {
    let n = n as f32;
    let room = width - 2. * 18.;
    room >= n * CARD_MIN * ui::text_scale() + (n - 1.) * GAP
}

/// Rows so narrow (the pane docked at the right in a small window, a big text size) that a
/// button beside the words would squeeze them: it goes under them.
fn tight(width: f32) -> bool {
    width < 420. * ui::text_scale()
}

/// The pane's content: the ways to add a torrent to `kind`, in a pane `width` px wide.
pub fn render(model: &Entity<AppModel>, kind: Kind, width: f32, p: &Palette) -> AnyElement {
    let list = ways(kind);
    let cards = as_cards(list.len(), width);
    let mut body = div()
        .flex()
        .gap(px(if cards { GAP } else { 0. }))
        .px(px(18.))
        .py(px(if cards { 14. } else { 6. }));
    body = if cards {
        body.items_stretch()
    } else {
        body.flex_col()
    };
    for (i, w) in list.into_iter().enumerate() {
        let m = model.clone();
        let button = w.go.map(|(label, what)| {
            ui::tool_button(
                SharedString::from(format!("{}-go", w.id)),
                Btn::Outline,
                button_icon(what),
                Some(label),
                true,
                p,
            )
            .debug_selector(move || format!("{}-go", w.id))
            .on_click(move |_, _, cx| {
                m.update(cx, |m, cx| open(m, what, cx));
            })
        });
        let way = if cards {
            card(&w, p).children(button.map(|b| div().mt_auto().pt(px(6.)).flex().child(b)))
        } else {
            row(&w, i > 0, button, tight(width), p)
        };
        body = body.child(way.debug_selector(move || w.id.to_owned()));
    }
    div()
        .named("cl-ways")
        .size_full()
        .overflow_y_scroll()
        .child(body)
        .into_any_element()
}

/// The small sign on a way's button.
fn button_icon(o: Open) -> &'static str {
    match o {
        Open::Links => "link",
        Open::Search => "telescope",
        Open::Rss => "rss",
        Open::Create => "file-plus",
    }
}

fn title(w: &Way, size: f32, p: &Palette) -> Div {
    div()
        .text_size(theme::fs(size))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.text)
        .child(w.title)
}

fn words(w: &Way, p: &Palette) -> Div {
    div()
        .text(11.5, 16.)
        .text_color(p.text_2)
        .child(w.text)
}

/// A card: the sign, what to do, how; its button goes at the foot.
fn card(w: &Way, p: &Palette) -> gpui_kit::Stateful<Div> {
    div()
        .id(w.id)
        .rest()
        .col()
        .gap(px(6.))
        .p(px(14.))
        .rounded(theme::r(12.))
        .border_1()
        .border_color(p.line_2)
        .child(theme::svg_icon(w.icon, 20., p.blue))
        .child(title(w, 13., p))
        .child(words(w, p))
}

/// A row: the sign, what to do and how beside it; its button at the right, or under the words
/// when `tight`. `ruled`: a hairline over it parts it from the one above.
fn row(
    w: &Way,
    ruled: bool,
    button: Option<gpui_kit::Stateful<Div>>,
    tight: bool,
    p: &Palette,
) -> gpui_kit::Stateful<Div> {
    let (under, beside) = if tight { (button, None) } else { (None, button) };
    div()
        .id(w.id)
        .row(12.)
        .py(px(5.))
        .when(ruled, |d| d.border_t_1().border_color(p.line))
        .child(theme::svg_icon(w.icon, 20., p.blue))
        .child(
            div()
                .rest()
                .col()
                .child(title(w, 12.5, p))
                .child(words(w, p))
                .children(under.map(|b| div().pt(px(5.)).pb(px(3.)).flex().child(b))),
        )
        .children(beside)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intake_has_four_ways_and_air_three() {
        let _g = crate::i18n::TEST_LOCK.lock();
        let go = |k| -> Vec<Option<Open>> {
            ways(k).iter().map(|w| w.go.map(|(_, o)| o)).collect()
        };
        assert_eq!(
            go(Kind::Intake),
            [None, Some(Open::Links), Some(Open::Search), Some(Open::Rss)]
        );
        // Search and RSS download into Intake: Air offers making a torrent instead.
        assert_eq!(go(Kind::Air), [None, Some(Open::Links), Some(Open::Create)]);
        let ids: std::collections::HashSet<_> = ways(Kind::Intake)
            .iter()
            .chain(ways(Kind::Air).iter())
            .map(|w| w.id)
            .collect();
        assert_eq!(ids.len(), 5, "one id a way");
    }

    #[test]
    fn a_wide_pane_shows_cards_and_a_narrow_one_rows() {
        let _g = crate::i18n::TEST_LOCK.lock();
        // Under the table in a 1200 px window (the sidebar takes 215): four cards.
        assert!(as_cards(4, 1200. - 215.));
        // Docked on the right (480 px) or a 960 px window at 125 %: rows.
        assert!(!as_cards(4, 480.));
        assert!(!as_cards(4, 400.));
    }
}
