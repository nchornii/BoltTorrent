//! The facts of a torrent in Classic's «Общее»: groups of a label and its value beside it. A label
//! and its value stood at the two ends of a line 300 px long, and related facts stood in three
//! columns; here the value begins right after the labels, in one line with the bars over them, and
//! each column is read downwards.

use gpui_kit::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::{
    theme::{self, KeyStop as _, Words as _, Palette},
    views::{
        explain::Explain,
        tablo::{figures_width, text_width},
    },
};

use super::{DetailsView, ui};

/// Between a label and its value, between two columns, between two groups in one column.
pub(super) const GAP: f32 = 12.;
pub(super) const BETWEEN: f32 = 26.;
const GROUPS: f32 = 10.;
/// The least a value has: «↓ 5,1 МБ/с · ↑ 216 КБ/с» whole.
const VALUE: f32 = 176.;
/// The room of a label at least: the bars over the facts begin after it (`bar_row`).
pub(super) const LABEL: f32 = 96.;
/// The question mark after a label, with its gap.
const HELP: f32 = 18.;

/// What a press on a value does.
type Press = Box<dyn Fn(&mut DetailsView, &mut Context<DetailsView>)>;

pub(super) struct Fact {
    pub(super) id: &'static str,
    label: &'static str,
    pub(super) value: String,
    help: Option<Explain>,
    /// What the pointer reads; without it, the value where it is cut.
    tip: Option<String>,
    press: Option<Press>,
}

impl Fact {
    pub fn new(id: &'static str, label: &'static str, value: String) -> Self {
        Fact { id, label, value, help: None, tip: None, press: None }
    }

    pub fn help(mut self, help: Explain) -> Self {
        self.help = Some(help);
        self
    }

    pub fn tip(mut self, tip: Option<String>) -> Self {
        self.tip = tip;
        self
    }

    pub fn press(mut self, press: impl Fn(&mut DetailsView, &mut Context<DetailsView>) + 'static) -> Self {
        self.press = Some(Box::new(press));
        self
    }
}

/// How wide the labels are: the longest of them, no less than the bars' own.
pub(super) fn label_w(groups: &[Vec<Fact>], window: &Window) -> f32 {
    let size = theme::fs(12.5);
    let one = |f: &Fact| {
        text_width(window, f.label, size, FontWeight::NORMAL) + if f.help.is_some() { HELP } else { 0. }
    };
    groups
        .iter()
        .flatten()
        .map(one)
        .fold(LABEL * super::pane::text_scale(), f32::max)
        .ceil()
}

/// How many columns a pane `w` px wide has room for.
pub(super) fn columns(w: f32, scale: f32) -> usize {
    let one = (LABEL + VALUE) * scale + GAP;
    (((w - 32. + BETWEEN) / (one + BETWEEN)).floor() as usize).clamp(1, 3)
}

/// How wide the value of a fact is in a pane `w` px wide, beside labels `label` wide (`label_w`).
pub(super) fn value_w(w: f32, cols: usize, label: f32) -> f32 {
    (w - 32. - BETWEEN * (cols - 1) as f32) / cols as f32 - label - GAP
}

/// Which column each of `n` groups stands in: one after the other, round the columns, so that two
/// columns hold the first and the third, the second and the fourth.
fn column_of(group: usize, cols: usize) -> usize {
    group % cols
}

/// The groups side by side in `cols` columns of a pane `w` px wide, their labels `label` wide.
pub(super) fn grid(
    groups: Vec<Vec<Fact>>,
    cols: usize,
    label: f32,
    w: f32,
    p: &Palette,
    window: &Window,
    cx: &mut Context<DetailsView>,
) -> AnyElement {
    let room = (w - 32. - BETWEEN * (cols - 1) as f32) / cols as f32 - label - GAP;
    let mut columns: Vec<_> = (0..cols)
        .map(|_| div().rest().col().gap(px(GROUPS)))
        .collect();
    for (i, group) in groups.into_iter().enumerate().filter(|g| !g.1.is_empty()) {
        let lines = group.into_iter().map(|f| line(f, label, room, p, window, cx));
        let lines: Vec<_> = lines.collect();
        let at = column_of(i, cols);
        let column = std::mem::replace(&mut columns[at], div());
        columns[at] = column.child(div().col().children(lines));
    }
    div().flex().gap(px(BETWEEN)).children(columns).into_any_element()
}

fn line(
    f: Fact,
    label: f32,
    room: f32,
    p: &Palette,
    window: &Window,
    cx: &mut Context<DetailsView>,
) -> AnyElement {
    let cut = figures_width(window, &f.value, theme::fs(12.5), FontWeight::NORMAL) > room;
    let tip = f.tip.or_else(|| cut.then(|| f.value.clone()));
    let nothing = f.value == "—";
    let id = f.id;
    let value = div()
        .id(SharedString::from(id))
        .debug_selector(move || id.to_owned())
        .min_w_0()
        .truncate()
        .font_features(theme::tnum())
        .text_color(if nothing { p.text_3 } else { p.text })
        .child(f.value)
        .when_some(tip, |d, tip| d.tooltip(ui::tip(tip)));
    // A value that does something lights up around its words alone.
    let value = match f.press {
        None => value.into_any_element(),
        Some(press) => {
            let (hover, down) = (p.raise_2, p.raise_3);
            value
                .px(px(5.))
                .mx(px(-5.))
                .rounded(theme::r(4.))
                .cursor_pointer()
                .key_stop()
                .hover(move |s| s.bg(hover))
                .active(move |s| s.bg(down))
                .on_click(cx.listener(move |this, _, _, cx| press(this, cx)))
                .into_any_element()
        }
    };
    div()
        .flex()
        .items_center()
        .gap(px(GAP))
        .py(px(2.))
        .child(
            div()
                .w(px(label))
                .flex_shrink_0()
                .row(2.)
                .whitespace_nowrap()
                .text_color(p.text_3)
                .child(f.label)
                .children(f.help),
        )
        .child(div().rest().flex().child(value))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn facts_stand_in_as_many_columns_as_hold_a_speed() {
        assert_eq!(columns(1200. - 214., 1.), 3);
        assert_eq!(columns(960. - 214., 1.), 2);
        // A right pane, at its least and at its most.
        assert_eq!(columns(480., 1.), 1);
        assert_eq!(columns(760., 1.), 2);
        assert_eq!(columns(200., 1.), 1);
        // Bigger text needs wider columns.
        assert_eq!(columns(1200. - 268., 1.25), 2);
        assert_eq!(columns(560., 1.25), 1);
        for w in [400., 560., 745., 985., 1200., 1900.] {
            let n = columns(w, 1.);
            assert!(value_w(w, n, LABEL) >= VALUE || n == 1, "{w}: {n} columns");
        }
    }

    #[test]
    fn two_columns_keep_the_groups_in_their_order() {
        assert_eq!([0, 1, 2, 3].map(|g| column_of(g, 2)), [0, 1, 0, 1]);
        assert_eq!([0, 1, 2, 3].map(|g| column_of(g, 1)), [0, 0, 0, 0]);
    }
}
