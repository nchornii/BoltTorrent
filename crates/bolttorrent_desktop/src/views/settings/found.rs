//! What Settings' search finds, for its own box and for the command palette (Ctrl+P). The pages
//! are built once without being shown (`ui::search_begin`) and give up all their rows; `ask` says
//! which of them answer and how well. The best stand first: a page by its best row, a row under
//! the one it hangs on. When nothing answers what was typed, the other keyboard layout, then
//! one wrong letter and then a part of the words are tried on the same rows, so a search costs
//! one build of the pages.
//!
//! **For the palette**: `SettingsView::ready_for_palette` when the first letter comes,
//! `find_rows` (while a frame is drawn) and [`find_pages`] for what was typed; a row picked opens
//! its page with the row in sight (`AppModel::open_settings_at`).

use std::rc::Rc;

use gpui_kit::{
    AnyElement, Context, Div, FontWeight, InteractiveElement as _, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use super::{
    SettingsView, ask::{ABOUT_IT, Ask, Said}, group_of, menu_order, row_search, sayings,
    section_desc, section_score, section_svg, ui,
};
use crate::{
    api::{AppSettings, Snapshot},
    i18n::{L, Lf},
    model::SettingsSection,
    theme::{self, KeyStop as _, Words as _, Palette},
};

/// A row of Settings that answers what was typed in the palette.
pub struct Found {
    pub section: SettingsSection,
    pub id: SharedString,
    pub title: SharedString,
    /// It holds a part of what was typed, no row holds all of it.
    pub partly: bool,
}

/// What the search was read as last, and the pages that answered with their best row (none: the
/// page is only about it), the best first.
#[derive(Default)]
pub(super) struct Answer {
    pub ask: Rc<Ask>,
    pub pages: Vec<(SettingsSection, Option<SharedString>)>,
}

/// How what was typed had to be read for something to answer.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Read {
    AsTyped,
    OtherKeys,
    Forgiven,
    /// No row holds every word: those that hold the most.
    Partly,
}

/// One page among the results: its rows that answer, drawn, or a link to it when it has none.
struct Page {
    section: SettingsSection,
    rows: Vec<AnyElement>,
    /// The rows are its own (not the link).
    real: bool,
}

pub(super) struct Results {
    pages: Vec<Page>,
    read: Read,
    ask: Rc<Ask>,
}

impl Results {
    /// How many rows each page found has (0: the page itself).
    pub fn counts(&self) -> Vec<(SettingsSection, usize)> {
        self.pages.iter().map(|p| (p.section, if p.real { p.rows.len() } else { 0 })).collect()
    }

    /// The line under «Поиск».
    pub fn words(&self) -> String {
        let total: usize = self.counts().iter().map(|(_, n)| n).sum();
        let links = self.pages.iter().filter(|p| !p.real).count();
        let said = self.ask.text();
        match self.read {
            _ if self.pages.is_empty() => L("Nothing found", "Ничего не нашлось").to_owned(),
            Read::OtherKeys => Lf!(
                "In the other keyboard layout it is “{said}”. Found: {links}",
                "В другой раскладке это «{said}». Найдено: {links}",
                links = total + links,
            ),
            Read::Forgiven | Read::Partly => Lf!(
                "No exact match. Close to it: {links}",
                "Точного совпадения нет. Похожих: {links}",
                links = total + links,
            ),
            Read::AsTyped if total == 0 => {
                Lf!("Sections: {links}", "Разделов: {links}")
            }
            Read::AsTyped => Lf!("Found: {total}", "Найдено: {total}"),
        }
    }
}

/// The rows of every page, as the pages gave them up.
type Rows = Vec<(SettingsSection, Vec<ui::Family>)>;

/// The pages that answer `ask` themselves, whatever their rows say, the best first.
fn pages_about(ask: &Ask) -> Vec<(SettingsSection, u16)> {
    let mut out: Vec<_> =
        menu_order().filter_map(|s| section_score(s, ask).map(|score| (s, score))).collect();
    out.sort_by_key(|(_, score)| std::cmp::Reverse(*score));
    out
}

/// Every row as it speaks for itself, one after another.
fn said_by(rows: &Rows, see: &mut dyn FnMut(&Said)) {
    for (s, families) in rows {
        families.iter().for_each(|f| f.each_said(s.label(), see));
    }
}

/// The question that something answers: as typed, else in the other layout, else with a letter
/// forgiven, else as far as any row holds it; as typed when nothing answers at all.
fn read(q: &str, rows: &Rows) -> (Ask, Read) {
    let answered = |ask: &Ask| {
        rows.iter().any(|(s, f)| f.iter().any(|f| f.answers(ask, s.label())))
            || !pages_about(ask).is_empty()
    };
    let typed = Ask::new(q);
    if typed.is_empty() || answered(&typed) {
        return (typed, Read::AsTyped);
    }
    let turned = crate::text_match::other_layout(q).map(|t| Ask::new(&t));
    match Ask::others(q).into_iter().find(answered) {
        Some(a) if turned.as_ref() == Some(&a) => (a, Read::OtherKeys),
        Some(a) => (a, Read::Forgiven),
        None => {
            let part = std::iter::once(typed.clone())
                .chain(Ask::others(q))
                .find_map(|a| a.partly(|see| said_by(rows, see)));
            part.map_or((typed, Read::AsTyped), |a| (a, Read::Partly))
        }
    }
}

/// The sections of Settings that answer what was typed by their name or what they are about, the
/// best first; as `find_rows` reads it (words apart, wishes, the other layout, one wrong letter).
pub fn find_pages(q: &str) -> Vec<SettingsSection> {
    let mut asks = std::iter::once(Ask::new(q)).chain(Ask::others(q));
    let found = asks.find_map(|a| Some(pages_about(&a)).filter(|p| !p.is_empty()));
    found.unwrap_or_default().into_iter().map(|(s, _)| s).collect()
}

impl SettingsView {
    /// What some pages show is read from the engine first: asked for as the search begins.
    pub fn ready_for_palette(&mut self, cx: &mut Context<Self>) {
        self.load_for_search(cx);
    }

    /// All rows of the pages, built but not shown. Pages are built only while a frame is drawn.
    fn all_rows(
        &mut self,
        app: &AppSettings,
        snap: &Snapshot,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Rows {
        let mut out = Vec::new();
        for s in menu_order().filter(|s| row_search(*s)) {
            ui::search_begin();
            let _ = self.page(s, app, snap, p, window, cx);
            out.push((s, ui::search_end()));
        }
        out
    }

    /// The rows that answer `q`, the best first. Rows that only mention it in their hints come
    /// when there are no others.
    pub fn find_rows(
        &mut self,
        q: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<Found> {
        let (Some(app), Some(snap)) = (self.app(cx), self.model.read(cx).snap.clone()) else {
            return Vec::new();
        };
        if Ask::new(q).is_empty() {
            return Vec::new();
        }
        let p = theme::colors(cx);
        let mut rows = self.all_rows(&app, &snap, &p, window, cx);
        // The shortcuts are the palette's own commands.
        rows.retain(|(s, _)| *s != SettingsSection::Keys);
        let (ask, _) = read(q, &rows);
        let mut hits = Vec::new();
        for (section, families) in &rows {
            for f in families {
                for (score, row) in f.each(&ask, section.label()) {
                    let (id, title) = (row.id().clone(), row.title().clone());
                    hits.push((score, Found { section: *section, id, title, partly: ask.is_part() }));
                }
            }
        }
        if hits.iter().any(|(score, _)| *score >= ABOUT_IT) {
            hits.retain(|(score, _)| *score >= ABOUT_IT);
        }
        hits.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        hits.into_iter().map(|(_, f)| f).collect()
    }

    /// The search for `q`: the rows of every page that answer it, live, and a link to each other
    /// page that is about it. Rows that only mention it come when there are no others. `found`
    /// hears where Enter and the menu lead.
    pub(super) fn search_all(
        &mut self,
        q: &str,
        app: &AppSettings,
        snap: &Snapshot,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Results {
        let rows = self.all_rows(app, snap, p, window, cx);
        let (ask, read) = read(q, &rows);
        let ask = Rc::new(ask);
        let mut pages = Vec::new();
        // Each row is read once a frame.
        let read_rows: Vec<(SettingsSection, Vec<ui::Hit>)> = rows
            .into_iter()
            .map(|(s, families)| {
                (s, families.into_iter().filter_map(|f| f.hit(&ask, s.label())).collect())
            })
            .collect();
        let about_it = read_rows.iter().flat_map(|(_, hits)| hits).any(|h| h.best >= ABOUT_IT);
        let least = if about_it { ABOUT_IT } else { 0 };
        for (section, mut hits) in read_rows {
            hits.retain(|h| h.best >= least);
            hits.sort_by_key(|h| std::cmp::Reverse(h.best));
            let Some(first) = hits.first() else { continue };
            let (best, row) = (first.best, first.id());
            let rows = hits.into_iter().flat_map(|h| h.rows(least)).collect();
            pages.push((best, Some(row), Page { section, rows: ui::draw_found(ask.clone(), rows, p), real: true }));
        }
        pages.sort_by_key(|(score, ..)| std::cmp::Reverse(*score));
        // No row says it, but the page is about it: a link to the page, after the rows.
        for (section, score) in pages_about(&ask) {
            if pages.iter().any(|(.., p)| p.section == section) {
                continue;
            }
            let link = ui::Row::new(SharedString::from(format!("set-find-{}", section.key())), section.label())
                .hint(section_desc(section))
                .control(ui::chevron(p))
                .link()
                .on_click(cx.listener(move |this, _, window, cx| this.open_found(section, window, cx)));
            let rows = ui::draw_found(ask.clone(), vec![link], p);
            pages.push((score, None, Page { section, rows, real: false }));
        }
        self.found = Answer {
            ask: ask.clone(),
            pages: pages.iter().map(|(_, row, p)| (p.section, row.clone())).collect(),
        };
        Results { pages: pages.into_iter().map(|(.., p)| p).collect(), read, ask }
    }

    /// The body while searching: the results under the crumbs of their sections, or what to try
    /// instead.
    pub(super) fn results(
        &mut self,
        q: &str,
        found: Results,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        if found.pages.is_empty() {
            return self.nothing_found(q, p, cx);
        }
        let mut body = div().col();
        for Page { section: s, rows, .. } in found.pages {
            let words = ui::crumb_words(group_of(s), s.label(), p);
            let frame =
                ui::group_frame(Some(section_svg(s)), words, None, None, ui::card(rows, p), p);
            body = body.child(ui::part(s.label(), false, frame, p));
        }
        body
    }

    /// «По «…» ничего нет», with words that find something, a press each.
    fn nothing_found(&mut self, q: &str, p: &Palette, cx: &mut Context<Self>) -> Div {
        let words = [
            ("folder", L("folder", "папка")),
            ("speed", L("speed", "скорость")),
            ("seeding", L("seeding", "раздача")),
            ("port", L("port", "порт")),
            ("notifications", L("notifications", "уведомления")),
        ];
        let mut tries = div().mt(px(6.)).flex().flex_wrap().justify_center().gap(px(8.));
        for (id, word) in words {
            tries = tries.child(
                ui::button(SharedString::from(format!("set-try-{id}")), None, word, p)
                    .on_click(cx.listener(move |this, _, window, cx| this.search_for(word, window, cx))),
            );
        }
        let (hover, press) = (p.raise_2, p.raise_3);
        div()
            .pt(px(70.))
            .px(px(40.))
            .col()
            .items_center()
            .text_center()
            .gap(px(8.))
            .text_color(p.text_2)
            .child(
                div()
                    .size(px(48.))
                    .rounded_full()
                    .bg(p.raise_2)
                    .middle()
                    .child(theme::svg_icon("search", 20., p.text_2)),
            )
            .child(
                div()
                    .text(15., 20.)
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(Lf!("Nothing for “{q}”", "По «{q}» ничего нет")),
            )
            .child(
                div()
                    .text(12.5, 18.)
                    .child(sayings::another_way()),
            )
            .child(tries)
            .child(
                div()
                    .id("set-search-none-clear")
                    .mt(px(6.))
                    .h(px(28.))
                    .px(px(10.))
                    .rounded(theme::r(6.))
                    .flex()
                    .items_center()
                    .text_size(theme::fs(12.5))
                    .font_weight(FontWeight::MEDIUM)
                    .text_color(p.text)
                    .cursor_pointer()
                    .key_stop()
                    .hover(move |s| s.bg(hover))
                    .active(move |s| s.bg(press))
                    .child(L("Clear the search", "Очистить поиск"))
                    .on_click(cx.listener(|this, _, window, cx| this.clear_search(window, cx))),
            )
    }
}
