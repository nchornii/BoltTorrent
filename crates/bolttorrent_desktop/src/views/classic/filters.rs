//! The filters at work, said in a slim line over the table: each with a cross of its own, how many
//! torrents are left of all, and one way out of them together. The sidebar lights what is chosen
//! in it and the search box shows its own words, so a filter alone that is in sight needs no line
//! (the table would jump at every press on a status); the line is there for two and more, which
//! narrow each other, and for one whose section is folded or whose sidebar is hidden.

use gpui_kit::{
    AnyElement, Context, InteractiveElement as _, IntoElement, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::Kind,
    i18n::{L, Lf},
    layout::{ClassicLayout, Section},
    model::AppModel,
    theme::{self, KeyStop as _, Words as _, Palette},
    views::list::find::TrackerFilter,
};

use super::{
    ClassicView, Frame, Status, side, size,
    ui::{self, grouped},
};

/// One filter at work.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum Part {
    /// The merged list shows one network only.
    Net(Kind),
    Status(Status),
    /// The empty string: torrents without one, here and in the two below.
    Category(String),
    Tag(String),
    Folder(String),
    Tracker(TrackerFilter),
    /// What the search box says.
    Search(String),
}

impl Part {
    pub(super) fn label(&self, m: &AppModel) -> String {
        match self {
            Part::Net(k) => m.kind_name(*k),
            Part::Status(s) => s.label().to_owned(),
            Part::Category(c) if c.is_empty() => L("No category", "Без категории").to_owned(),
            Part::Tag(x) if x.is_empty() => L("No tags", "Без меток").to_owned(),
            Part::Category(x) | Part::Tag(x) => x.clone(),
            Part::Folder(x) => side::short_path(x),
            Part::Tracker(f) => f.label(),
            Part::Search(q) => ui::quoted(q),
        }
    }

    /// The words are the program's own: they are never cut, a name gives way first.
    fn whole(&self) -> bool {
        match self {
            Part::Net(_) | Part::Status(_) => true,
            Part::Category(x) | Part::Tag(x) => x.is_empty(),
            Part::Tracker(f) => !matches!(f, TrackerFilter::Site(_)),
            Part::Folder(_) | Part::Search(_) => false,
        }
    }

    /// Whether something in sight says it already: the search box, or a line lit in the sidebar.
    fn in_sight(&self, l: &ClassicLayout) -> bool {
        let section = match self {
            Part::Search(_) => return true,
            Part::Net(_) => Section::Network,
            Part::Status(_) => Section::Status,
            Part::Category(_) => Section::Categories,
            Part::Tag(_) => Section::Tags,
            Part::Folder(_) => Section::Folders,
            Part::Tracker(_) => Section::Trackers,
        };
        l.side && !l.folded(section) && !l.hidden_sections.contains(&section)
    }

    /// The mark its line has in the sidebar.
    fn mark(&self, p: &Palette) -> AnyElement {
        let icon = |name: &'static str| theme::svg_icon(name, 12., p.text_3).into_any_element();
        let dot = |c: gpui_kit::Hsla, round: bool| {
            div()
                .flex_shrink_0()
                .mx(px(2.))
                .size(px(8.))
                .map(|d| if round { d.rounded_full() } else { d.rounded(theme::r(3.)) })
                .bg(c)
                .into_any_element()
        };
        match self {
            Part::Net(k) => dot(if *k == Kind::Intake { p.blue } else { p.green }, true),
            Part::Status(s) => {
                let (name, color) = side::status_icon(*s, p);
                theme::svg_icon_as(name, 12., color, true).into_any_element()
            }
            Part::Category(c) if !c.is_empty() => dot(ui::cat_color(c, p), false),
            Part::Category(_) => icon("circle-dashed"),
            Part::Tag(x) => icon(if x.is_empty() { "circle-dashed" } else { "tag" }),
            Part::Folder(_) => icon("folder"),
            Part::Tracker(f) => icon(f.icon()),
            Part::Search(_) => icon("search"),
        }
    }
}

/// Whether the line stands over the table for these filters.
fn line_shows(parts: &[Part], l: &ClassicLayout) -> bool {
    parts.len() > 1 || parts.iter().any(|x| !x.in_sight(l))
}

/// «3 из 214»: how many torrents the filters leave of all.
pub(super) fn of_all(shown: usize, all: usize) -> String {
    let (n, all) = (grouped(shown as u64), grouped(all as u64));
    Lf!("{n} of {all}", "{n} из {all}")
}

impl ClassicView {
    /// The filters at work, in the order of the sidebar, the search last.
    pub(super) fn filter_parts(&self, search: &str) -> Vec<Part> {
        let mut out = Vec::new();
        out.extend(self.net.map(Part::Net));
        if self.status != Status::All {
            out.push(Part::Status(self.status));
        }
        out.extend(self.category.clone().map(Part::Category));
        out.extend(self.tag.clone().map(Part::Tag));
        out.extend(self.folder.clone().map(Part::Folder));
        out.extend(self.tracker.clone().map(Part::Tracker));
        let q = search.trim();
        if !q.is_empty() {
            out.push(Part::Search(q.to_owned()));
        }
        out
    }

    /// One filter goes, the others stay.
    fn drop_filter(&mut self, part: &Part, cx: &mut Context<Self>) {
        match part {
            Part::Net(_) => self.net = None,
            Part::Status(_) => self.status = Status::All,
            Part::Category(_) => self.category = None,
            Part::Tag(_) => self.tag = None,
            Part::Folder(_) => self.folder = None,
            Part::Tracker(_) => self.tracker = None,
            Part::Search(_) => self
                .model
                .update(cx, |m, cx| m.set_search(String::new(), cx)),
        }
        cx.notify();
    }

    /// All of them go, the search too.
    pub(super) fn reset_filters(&mut self, cx: &mut Context<Self>) {
        self.clear_filters();
        self.net = None;
        self.model
            .update(cx, |m, cx| m.set_search(String::new(), cx));
        cx.notify();
    }

    /// The line of the filters `parts`, where it is needed.
    pub(super) fn render_filters(
        &self,
        f: &Frame,
        parts: &[Part],
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if !f.ready || f.whole == 0 || !line_shows(parts, &self.layout(cx)) {
            return None;
        }
        let (rest, hover, press) = (p.raise_2, p.raise_3, p.line_2);
        let high = size::part(20., 18.);
        let chips = parts.iter().enumerate().map(|(i, part)| {
            let label = part.label(self.model.read(cx));
            let whole = part.whole();
            let act = L("Remove this filter", "Убрать этот фильтр");
            let tip = match part {
                Part::Folder(path) => format!("{path}\n{act}"),
                _ => act.to_owned(),
            };
            let gone = part.clone();
            div()
                .id(("cl-filter", i))
                .debug_selector(move || format!("cl-filter-{i}"))
                .h(px(high))
                .pl(px(6.))
                .pr(px(5.))
                .rounded(theme::r(5.))
                .row(5.)
                .map(|d| if whole { d.flex_shrink_0() } else { d.min_w(px(64.)) })
                .bg(rest)
                .text_color(p.text)
                .cursor_pointer()
                .key_stop()
                .hover(move |s| s.bg(hover))
                .active(move |s| s.bg(press))
                .child(part.mark(p))
                .child(
                    div()
                        .map(|d| if whole { d.flex_shrink_0() } else { d.min_w_0().truncate() })
                        .child(SharedString::from(label)),
                )
                .child(theme::svg_icon("x", 12., p.text_2))
                .tooltip(ui::tip(tip))
                .on_click(cx.listener(move |this, _, _, cx| this.drop_filter(&gone, cx)))
        });
        let chips: Vec<_> = chips.collect();
        let ink = p.text;
        Some(
            div()
                .named("cl-filters")
                .flex_shrink_0()
                .h(px(size::part(30., 25.)))
                .px(px(crate::layout::COL_PAD))
                .row(6.)
                .border_b_1()
                .border_color(p.line)
                .whitespace_nowrap()
                .text_size(theme::fs(11.5))
                .text_color(p.text_2)
                .font_features(theme::tnum())
                .children(chips)
                .child(
                    div()
                        .debug_selector(|| "cl-filters-count".to_owned())
                        .flex_shrink_0()
                        .ml(px(4.))
                        .child(of_all(f.shown(), f.whole)),
                )
                .child(div().flex_1())
                .child(
                    div()
                        .named("cl-filters-reset")
                        .flex_shrink_0()
                        .h(px(high))
                        .px(px(7.))
                        .mr(px(-7.))
                        .rounded(theme::r(5.))
                        .flex()
                        .items_center()
                        .cursor_pointer()
                        .key_stop()
                        .hover(move |s| s.bg(rest).text_color(ink))
                        .active(move |s| s.bg(hover).text_color(ink))
                        .child(L("Reset", "Сбросить"))
                        .on_click(cx.listener(|this, _, _, cx| this.reset_filters(cx))),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_is_there_for_what_nothing_else_says() {
        let mut l = ClassicLayout::default();
        let status = Part::Status(Status::Downloading);
        let linux = Part::Category("Linux".into());
        let search = Part::Search("arch".into());
        assert!(!line_shows(&[], &l));
        // Lit in the sidebar, or in its own box: no line, and no jump of the table.
        let one = |x: &Part, l: &ClassicLayout| line_shows(std::slice::from_ref(x), l);
        assert!(!one(&status, &l));
        assert!(!one(&search, &l));
        // Together they narrow each other.
        assert!(line_shows(&[status.clone(), linux.clone()], &l));
        assert!(line_shows(&[status.clone(), search.clone()], &l));
        l.folded_sections.push(Section::Categories);
        assert!(one(&linux, &l), "its section is folded");
        assert!(!one(&status, &l));
        l.hidden_sections.push(Section::Status);
        assert!(one(&status, &l), "its section is hidden");
        let l = ClassicLayout {
            side: false,
            ..ClassicLayout::default()
        };
        assert!(one(&status, &l), "the sidebar is hidden");
        assert!(!one(&search, &l), "the box is there");
    }
}
