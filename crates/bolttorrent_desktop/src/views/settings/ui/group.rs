//! A group of a page: its heading, the line under it and its card.

use super::*;
use crate::theme::Words as _;
use super::pass::PASS;

/// A group of a page: a plain semibold heading (with an optional scope tag) over one card that
/// holds its rows. See the module's documentation.
pub struct Group {
    pub(super) title: SharedString,
    scope: Option<(&'static str, SharedString)>,
    pub(super) icon: Option<&'static str>,
    pub(super) about: Option<SharedString>,
    pub(super) rows: Vec<Row>,
}

impl FluentBuilder for Group {}

impl Group {
    pub fn new(title: impl Into<SharedString>) -> Self {
        Group {
            title: title.into(),
            scope: None,
            icon: None,
            about: None,
            rows: Vec::new(),
        }
    }

    /// The icon before the heading (16 px, quiet): what the group is about at a glance.
    pub fn icon(mut self, icon: &'static str) -> Self {
        self.icon = Some(icon);
        self
    }

    /// «Что здесь»: one quiet line under the heading that says what the group holds, in plain
    /// words. The search finds it too (then the whole group answers).
    pub fn about(mut self, about: impl Into<SharedString>) -> Self {
        self.about = Some(said(&about.into()));
        self
    }

    /// A tag after the heading: a Lucide icon and a word (`.c-scope`).
    pub fn scope(mut self, icon: &'static str, text: impl Into<SharedString>) -> Self {
        self.scope = Some((icon, text.into()));
        self
    }

    /// «↓ Обычная сеть»: the group is about the regular network (Intake) only. Said while Air is
    /// on (`air`): alone, the network needs no name.
    pub fn intake(self, air: bool) -> Self {
        if air {
            self.scope("inbox", L("Regular network", "Обычная сеть"))
        } else {
            self
        }
    }

    /// «↑ Эфир»: the group is about Air only.
    pub fn air(self) -> Self {
        self.scope(AIR_ICON, L("Air", "Эфир"))
    }

    pub fn row(mut self, row: Row) -> Self {
        self.rows.push(row);
        self
    }

    pub fn rows(mut self, rows: impl IntoIterator<Item = Row>) -> Self {
        self.rows.extend(rows);
        self
    }

    /// The heading and the card; in a search pass, nothing: the rows go to the frame. In a
    /// changed pass those whose value is not the default do.
    pub fn build(self, p: &Palette) -> AnyElement {
        match pass_ask().1 {
            Mode::Search => {
                let found = families(&self.title, &self.about, self.rows);
                PASS.with(|f| {
                    if let Some(f) = f.borrow_mut().as_mut() {
                        f.families.extend(found);
                    }
                });
                return div().into_any_element();
            }
            Mode::Changed => {
                let rows = self.rows.into_iter().filter(|r| r.reset.is_some());
                PASS.with(|f| {
                    if let Some(f) = f.borrow_mut().as_mut() {
                        f.found.extend(rows);
                    }
                });
                return div().into_any_element();
            }
            Mode::Page => {}
        }
        if self.rows.is_empty() {
            return div().into_any_element();
        }
        let air = self.scope.as_ref().is_some_and(|(icon, _)| *icon == AIR_ICON);
        let rows = card(in_card(self.rows, p), p);
        let frame = group_frame(self.icon, self.title.clone(), self.scope, self.about, rows, p);
        part(self.title, air, frame, p).into_any_element()
    }
}

/// The icon of the tag «↑ Эфир».
const AIR_ICON: &str = "radio-tower";

/// The room over a group: more than anything inside one takes, so a page reads as a few blocks.
pub const GROUP_GAP: f32 = 36.;

/// A group on its page: its heading (the icon, the words, the scope tag), the «что здесь» line
/// and `content` (its card) under them.
pub fn group_frame(
    icon: Option<&'static str>,
    title: impl IntoElement,
    scope: Option<(&'static str, SharedString)>,
    about: Option<SharedString>,
    content: impl IntoElement,
    p: &Palette,
) -> Div {
    let iconed = icon.is_some();
    div()
        .pt(px(GROUP_GAP))
        .col()
        .child(heading_with(icon, title, scope, p))
        .when_some(about, |d, a| d.child(about_line(a, iconed, p)))
        .child(div().mt(px(12.)).child(content))
}

/// A quiet line of the page that is no group («Часто нужно»).
pub fn line_frame(label: &'static str, content: Div, p: &Palette) -> Div {
    div()
        .mt(px(20.))
        .flex()
        .items_start()
        .text(12.5, 18.)
        .child(
            div()
                .flex_shrink_0()
                .ml(px(2.))
                .mr(px(14.))
                .text_color(p.text_3)
                .child(label),
        )
        .child(content.rest())
}

/// The room a group's icon takes before its heading: the «что здесь» line starts under the
/// heading's words.
const ICON_ROOM: f32 = 26.;

/// `.g-about`: the quiet line under a group's heading (under its words when it has an icon).
fn about_line(text: SharedString, iconed: bool, p: &Palette) -> Div {
    div()
        .mt(px(3.))
        .ml(px(2. + if iconed { ICON_ROOM } else { 0. }))
        .mr(px(2.))
        .max_w(hint_width())
        .text(13., 19.)
        .text_color(p.text_2)
        .child(text)
}

/// The icon before a group's heading: 16 px, in the second text colour, in a place as wide for
/// every group.
fn heading_icon(i: &'static str, p: &Palette) -> Div {
    div()
        .flex_shrink_0()
        .w(px(ICON_ROOM - 8.))
        .mr(px(8.))
        .middle()
        .text_color(p.text_2)
        .child(theme::svg_icon_inherit(i, 16.))
}

/// [`heading`] with an icon before the words.
fn heading_with(
    icon: Option<&'static str>,
    title: impl IntoElement,
    scope: Option<(&'static str, SharedString)>,
    p: &Palette,
) -> Div {
    let lead = icon.map(|i| heading_icon(i, p));
    heading(div().flex().items_center().children(lead).child(title), scope, p)
}

/// `.g-gh`: the heading of a group (15.5 px semibold, the scope tag after it).
pub fn heading(
    title: impl IntoElement,
    scope: Option<(&'static str, SharedString)>,
    p: &Palette,
) -> Div {
    div()
        .flex()
        .items_center()
        .mx(px(2.))
        .text(15.5, 22.)
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.text)
        .child(title)
        .when_some(scope, |d, (icon, text)| d.child(scope_tag(icon, text, p)))
}

/// The heading of a section's rows among search results and «Изменено вами»: «Передача ›»
/// quiet, then the section.
pub fn crumb_words(group: &str, section: &str, p: &Palette) -> Div {
    div()
        .flex()
        .flex_wrap()
        .items_center()
        .child(
            div()
                .mr(px(5.))
                .font_weight(FontWeight::MEDIUM)
                .text_color(p.text_3)
                .child(format!("{group} ›")),
        )
        .child(section.to_owned())
}

/// `.g-card`: one rounded card (radius 12, `raise`, a hairline; light themes add a faint
/// shadow) with hairlines between its rows.
pub fn card(rows: Vec<AnyElement>, p: &Palette) -> Div {
    let line = p.line;
    let mut c = div()
        .col()
        .rounded(theme::r(12.))
        .bg(p.raise)
        .border_1()
        .border_color(p.line)
        .overflow_hidden();
    if !p.dark {
        c = c.shadow(vec![gpui_kit::BoxShadow {
            color: gpui_kit::black().opacity(0.04),
            offset: gpui_kit::point(px(0.), px(1.)),
            blur_radius: px(2.),
            spread_radius: px(0.),
            inset: false,
        }]);
    }
    for (i, r) in rows.into_iter().enumerate() {
        c = c.child(div().when(i > 0, |d| d.border_t_1().border_color(line)).child(r));
    }
    c
}

/// `.c-scope`: «↓ Обычная сеть» after a group's heading.
pub fn scope_tag(icon: &'static str, text: impl Into<SharedString>, p: &Palette) -> Div {
    div()
        .flex_shrink_0()
        .row(4.)
        .h(px(20.))
        .pl(px(5.))
        .pr(px(7.))
        .ml(px(8.))
        .rounded(theme::r(10.))
        .bg(p.raise_2)
        .text_color(p.text_2)
        .text(11., 14.)
        .font_weight(FontWeight::MEDIUM)
        .child(theme::svg_icon(icon, 12., p.text_2))
        .child(text.into())
}
