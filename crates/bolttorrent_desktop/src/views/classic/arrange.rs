//! How the table looks, in one list of lines for the two places people look for it: «Вид» of the
//! menu bar and the right click on the table's header. Every line is one action with what it
//! changes, so the menu bar of a Mac takes them as it takes the others.

use gpui_kit::{Action, App, Context, Window};

use crate::{
    appearance::Density,
    i18n::L,
    layout::{ClassicLayout, Column, GroupBy, RowOpen},
};

use super::{ClassicView, Pop};

/// Changes one thing about the table.
#[derive(Clone, Debug, PartialEq, Action)]
#[action(namespace = bolttorrent_classic, no_json, no_register)]
pub struct Arrange(pub Change);

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Change {
    Rows(Density),
    /// Every other row shaded; names in the colour of their state.
    Stripes,
    Tint,
    Group(GroupBy),
    /// A column shown or hidden.
    Column(Column),
    /// Columns without room stay and the table scrolls sideways.
    Wide,
    /// What a double click does: to a download, to a finished one.
    OpenActive(RowOpen),
    OpenDone(RowOpen),
}

/// The table as it is, for the ticks.
#[derive(Clone)]
pub struct Table {
    pub(super) l: ClassicLayout,
    pub(super) density: Density,
    /// Some filter is at work.
    pub(super) filtered: bool,
}

/// A line of these menus.
#[derive(Clone)]
pub(super) enum Node {
    Sep,
    /// A choice, ticked while it holds.
    Check(&'static str, bool, Change),
    Sub(&'static str, &'static str, Vec<Node>),
}

impl Table {
    pub(super) fn columns(&self) -> Node {
        let names = [
            (L("Download", "Загрузка"), "download"),
            (L("Network", "Сеть"), "network"),
            (L("Seeding and dates", "Раздача и даты"), "calendar"),
            (L("Labels and place", "Метки и место"), "tag"),
        ];
        let mut out: Vec<Node> = Column::GROUPS
            .iter()
            .zip(names)
            .map(|(cols, (name, icon))| {
                let one = |c: &Column| Node::Check(c.name(), !self.l.hidden.contains(c), Change::Column(*c));
                Node::Sub(name, icon, cols.iter().map(one).collect())
            })
            .collect();
        out.push(Node::Sep);
        out.push(Node::Check(
            L("Scroll sideways, hide nothing", "Прокручивать вбок, а не прятать"),
            self.l.wide,
            Change::Wide,
        ));
        Node::Sub(L("Columns", "Колонки"), "columns-3", out)
    }

    pub(super) fn rows(&self) -> Node {
        let high = |d: Density, name| Node::Check(name, self.density == d, Change::Rows(d));
        Node::Sub(
            L("Rows", "Строки"),
            "ruler",
            vec![
                high(Density::Compact, L("Compact", "Плотно")),
                high(Density::Normal, L("Normal", "Обычно")),
                high(Density::Comfortable, L("Roomy", "Просторно")),
                Node::Sep,
                Node::Check(L("Stripes", "Полосы через строку"), self.l.stripes, Change::Stripes),
                Node::Check(
                    L("Names coloured by state", "Цвет названия по статусу"),
                    self.l.tint,
                    Change::Tint,
                ),
            ],
        )
    }

    pub(super) fn groups(&self) -> Node {
        let one = |g: GroupBy| Node::Check(g.name(), self.l.group == g, Change::Group(g));
        Node::Sub(L("Group rows", "Группировка"), "rows", GroupBy::ALL.map(one).to_vec())
    }

    pub(super) fn double_click(&self) -> Node {
        let list = |now: RowOpen, change: fn(RowOpen) -> Change| -> Vec<Node> {
            let one = |o: RowOpen| Node::Check(o.name(), now == o, change(o));
            RowOpen::ALL.map(one).to_vec()
        };
        Node::Sub(
            L("Double click", "Двойной щелчок"),
            "hand",
            vec![
                Node::Sub(
                    L("While it downloads", "Пока качается"),
                    "circle-arrow-down",
                    list(self.l.open_active, Change::OpenActive),
                ),
                Node::Sub(
                    L("Once it is complete", "Когда скачано"),
                    "circle-check",
                    list(self.l.open_done, Change::OpenDone),
                ),
            ],
        )
    }
}

impl Node {
    /// The line in a menu of the layout (the header's).
    pub(super) fn pop(self) -> Pop {
        match self {
            Node::Sep => Pop::Sep,
            Node::Check(label, on, change) => {
                Pop::check(label, on, false, move |this, _, cx| this.arrange(change, cx))
            }
            Node::Sub(label, icon, nodes) => {
                Pop::sub(label, icon, nodes.into_iter().map(Node::pop).collect())
            }
        }
    }
}

impl ClassicView {
    pub(super) fn table_now(&self, cx: &App) -> Table {
        let m = self.model.read(cx);
        Table {
            l: m.prefs.layout.classic.clone(),
            density: m.prefs.appearance.density,
            filtered: !self.filter_parts(&m.search).is_empty(),
        }
    }

    pub(super) fn on_arrange(&mut self, a: &Arrange, _: &mut Window, cx: &mut Context<Self>) {
        self.arrange(a.0, cx);
    }

    fn arrange(&mut self, change: Change, cx: &mut Context<Self>) {
        if let Change::Rows(d) = change {
            self.model.update(cx, |m, cx| {
                let mut a = m.prefs.appearance.clone();
                a.density = d;
                m.set_appearance(a, cx);
            });
            return;
        }
        self.edit_layout(cx, |l| match change {
            Change::Rows(_) => {}
            Change::Stripes => l.stripes = !l.stripes,
            Change::Tint => l.tint = !l.tint,
            Change::Group(g) => l.group = g,
            Change::Column(c) => l.toggle_column(c),
            Change::Wide => l.wide = !l.wide,
            Change::OpenActive(o) => l.open_active = o,
            Change::OpenDone(o) => l.open_done = o,
        });
    }
}
