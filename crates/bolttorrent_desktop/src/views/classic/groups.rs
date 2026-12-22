//! The table's rows gathered under headings (the header's menu → «Группировка»): by status,
//! category, tracker, folder or the day they were added. A heading is as high as a row, so the
//! table keeps drawing only what is in sight; a click folds its group.

use std::{cmp::Ordering, collections::HashMap};

use gpui_kit::{
    AnyElement, Context, FontWeight, InteractiveElement as _, IntoElement, MouseButton,
    MouseDownEvent, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{StateName, Torrent},
    format::{bytes, local, speed},
    i18n::L,
    layout::GroupBy,
    theme::{self, Palette},
    views::list::sort::cmp_names,
};

use super::{ClassicView, site, table::row_height, ui::tok};

/// A group as this frame shows it: what passes the filters.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Group {
    pub label: String,
    pub n: usize,
    pub bytes: u64,
    pub down: u64,
    pub up: u64,
    /// Given away and received over all time, what the downloads still lack, peers connected.
    pub sent: u64,
    pub got: u64,
    pub left: u64,
    pub peers: u64,
    pub folded: bool,
}

/// A line of the table: a heading, or a row (its place among the shown rows).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Line {
    Head(usize),
    Row(usize),
}

/// The folder a torrent was put in. One of several files has a folder of its own there, named
/// after it (or as the engine says, `Torrent::root`): by that one every torrent would be alone.
pub fn place(t: &Torrent) -> &str {
    let path = t.folder.trim_end_matches(['\\', '/']);
    let Some(i) = path.rfind(['\\', '/']) else {
        return &t.folder;
    };
    if path[i + 1..] != *t.root.as_deref().unwrap_or(&t.original_name) {
        return &t.folder;
    }
    // A drive and the root keep their slash.
    let up = &path[..i];
    if up.is_empty() || up.ends_with(':') {
        &path[..=i]
    } else {
        up
    }
}

/// Which group a torrent is in: its place among the groups and its name. `now` is for the days.
pub fn group_of(by: GroupBy, t: &Torrent, now: u64) -> (u8, String) {
    use StateName as S;
    let none = |s: &'static str| (9, s.to_owned());
    match by {
        GroupBy::None => (0, String::new()),
        GroupBy::Status => {
            let (i, name) = match t.state {
                S::Downloading => (0, L("Downloading", "Качаются")),
                S::Seeding => (1, L("Seeding", "Раздаются")),
                S::Checking | S::Moving => (2, L("Checking and moving", "Проверка и перенос")),
                S::Queued => (3, L("Queued", "В очереди")),
                S::WaitingAdapter | S::WaitingNetwork => (4, L("Waiting", "Ждут сеть")),
                S::Loading => (4, L("Waiting to load", "Ещё не открыты")),
                S::Paused => (5, L("Paused", "На паузе")),
                S::Done => (6, crate::stops::Stop::Limit.word()),
                S::Error => (7, L("Errors", "Ошибки")),
            };
            (i, name.to_owned())
        }
        GroupBy::Category => match &t.category {
            Some(c) => (0, c.clone()),
            None => none(L("No category", "Без категории")),
        },
        GroupBy::Tracker => match t.trackers.first() {
            Some(x) => (0, site(&x.host)),
            None => none(L("Trackerless", "Без трекера")),
        },
        GroupBy::Folder => (0, place(t).to_owned()),
        GroupBy::Added => {
            let days = (local(now).date_naive() - local(t.added_unix).date_naive()).num_days();
            let (i, name) = match days {
                ..=0 => (0, L("Today", "Сегодня")),
                1 => (1, L("Yesterday", "Вчера")),
                2..=6 => (2, L("Last 7 days", "За 7 дней")),
                7..=29 => (3, L("Last 30 days", "За 30 дней")),
                _ => (4, L("Earlier", "Раньше")),
            };
            (i, name.to_owned())
        }
    }
}

/// The rows of `sorted` gathered by group, each group in the order it had: the rows, the group
/// of each, and the groups' names.
pub fn gather<'a>(
    sorted: &[&'a Torrent],
    by: GroupBy,
    now: u64,
) -> (Vec<&'a Torrent>, Vec<usize>, Vec<String>) {
    if by == GroupBy::None {
        return (sorted.to_vec(), Vec::new(), Vec::new());
    }
    gather_by(sorted, |t| group_of(by, t, now))
}

/// [`gather`] with the groups' places and names as `of` gives them.
pub fn gather_by<'a>(
    sorted: &[&'a Torrent],
    of: impl Fn(&Torrent) -> (u8, String),
) -> (Vec<&'a Torrent>, Vec<usize>, Vec<String>) {
    let mut groups: HashMap<(u8, String), Vec<&Torrent>> = HashMap::new();
    for t in sorted {
        groups.entry(of(t)).or_default().push(t);
    }
    let mut groups: Vec<_> = groups.into_iter().collect();
    groups.sort_by(|((i, a), _), ((j, b), _)| {
        i.cmp(j)
            .then_with(|| cmp_names(a, b, true))
            .then_with(|| a.cmp(b))
    });
    let mut rows = Vec::with_capacity(sorted.len());
    let mut of = Vec::with_capacity(sorted.len());
    let mut names = Vec::with_capacity(groups.len());
    for (i, ((_, name), list)) in groups.into_iter().enumerate() {
        of.extend(std::iter::repeat_n(i, list.len()));
        rows.extend(list);
        names.push(name);
    }
    (rows, of, names)
}

/// What the table draws, top to bottom: each group that holds something under its heading, a
/// folded one without its rows.
pub fn lines(groups: &[Group], rows: usize) -> Vec<Line> {
    if groups.is_empty() {
        return (0..rows).map(Line::Row).collect();
    }
    let mut out = Vec::with_capacity(rows + groups.len());
    let mut row = 0;
    for (i, g) in groups.iter().enumerate() {
        if g.n == 0 {
            continue;
        }
        out.push(Line::Head(i));
        if !g.folded {
            out.extend((row..row + g.n).map(Line::Row));
            row += g.n;
        }
    }
    out
}

/// Where row `i` stands among the lines.
pub fn line_of(lines: &[Line], i: usize) -> Option<usize> {
    match lines.get(i) {
        // Without groups a row is its own line.
        Some(Line::Row(r)) if *r == i => Some(i),
        _ => lines.iter().position(|l| *l == Line::Row(i)),
    }
}

impl Group {
    pub fn add(&mut self, t: &Torrent) {
        self.n += 1;
        self.bytes += t.selected_bytes;
        self.down += t.down_bps;
        self.up += t.up_bps;
        self.sent += t.uploaded_bytes;
        self.got += t.downloaded_bytes;
        self.left += super::table::left(t);
        self.peers += u64::from(t.peers_connected);
    }
}

impl ClassicView {
    pub(super) fn toggle_group(&mut self, label: &str, cx: &mut Context<Self>) {
        if !self.folded_groups.remove(label) {
            self.folded_groups.insert(label.to_owned());
        }
        cx.notify();
    }

    /// Every group folded, or unfolded.
    pub(super) fn fold_groups(&mut self, fold: bool, cx: &mut Context<Self>) {
        self.folded_groups = if fold {
            self.group_names.iter().cloned().collect()
        } else {
            Default::default()
        };
        cx.notify();
    }

    /// A heading: its name, how many rows it has, their size and speeds.
    pub(super) fn render_group(
        &self,
        i: usize,
        g: &Group,
        by: GroupBy,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hover = tok(p).hov;
        let (label, in_menu) = (g.label.clone(), g.label.clone());
        let moving = |icon: &'static str, v: u64| {
            (v > 0).then(|| {
                div()
                    .flex()
                    .items_center()
                    .gap(px(3.))
                    .child(theme::svg_icon_inherit(icon, 12.))
                    .child(speed(v))
            })
        };
        div()
            .id(("cl-group", i))
            .debug_selector(|| format!("cl-group-{}", g.label))
            .flex_shrink_0()
            .h(px(theme::row_h(row_height())))
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(10.))
            .border_b_1()
            .border_color(p.line)
            .bg(p.bg_2)
            .cursor_pointer()
            .hover(move |s| s.bg(hover))
            .whitespace_nowrap()
            .font_features(theme::tnum())
            .text_size(theme::fs(12.))
            .text_color(p.text_3)
            .child(theme::svg_icon_inherit(
                if g.folded { "chevron-right" } else { "chevron-down" },
                12.,
            ))
            .child(
                div()
                    .min_w_0()
                    .truncate()
                    .text_color(p.text)
                    .font_weight(FontWeight::SEMIBOLD)
                    .child(SharedString::from(g.label.clone())),
            )
            .child(g.n.to_string())
            .child(div().flex_1())
            .children(moving("arrow-down", g.down))
            .children(moving("arrow-up", g.up))
            .when(g.bytes > 0, |d| d.child(bytes(g.bytes)))
            .on_click(cx.listener(move |this, _, _, cx| this.toggle_group(&label, cx)))
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    let label = in_menu.clone();
                    let pass: super::filter_acts::Pass = std::rc::Rc::new(move |t: &Torrent| {
                        group_of(by, t, super::unix_now()).1 == label
                    });
                    this.group_menu(pass, ev.position, window, cx);
                }),
            )
            .into_any_element()
    }
}

/// Days go by their number, so that `Added` regroups at midnight.
pub fn stamp(by: GroupBy, t: &Torrent, h: &mut impl std::hash::Hasher) {
    use std::hash::Hash as _;
    match by {
        GroupBy::None | GroupBy::Status | GroupBy::Added => {}
        GroupBy::Category => t.category.hash(h),
        GroupBy::Folder => place(t).hash(h),
        GroupBy::Tracker => t.trackers.first().map(|x| &x.host).hash(h),
    }
}

/// How two labels that may be missing compare: the missing ones last.
pub fn cmp_labels(a: Option<&str>, b: Option<&str>) -> Ordering {
    match (a, b) {
        (Some(a), Some(b)) => cmp_names(a, b, true),
        (Some(_), None) => Ordering::Less,
        (None, Some(_)) => Ordering::Greater,
        (None, None) => Ordering::Equal,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{api::Kind, views::list::sort::tests::torrent};

    #[test]
    fn a_torrents_own_folder_is_not_its_place() {
        let mut t = torrent("x", Kind::Intake, StateName::Seeding);
        t.original_name = "Arch".to_owned();
        for (folder, at) in [
            ("D:\\Downloads\\Arch", "D:\\Downloads"),
            ("D:\\Downloads\\Arch\\", "D:\\Downloads"),
            ("D:\\Downloads", "D:\\Downloads"),
            ("D:\\Arch", "D:\\"),
            ("/Users/me/Arch", "/Users/me"),
            ("/Arch", "/"),
            ("", ""),
        ] {
            t.folder = folder.to_owned();
            assert_eq!(place(&t), at, "{folder}");
        }
        // Its own folder of another name than the torrent's.
        t.folder = "D:\\Downloads\\Mine".to_owned();
        assert_eq!(place(&t), "D:\\Downloads\\Mine");
        t.root = Some("Mine".to_owned());
        assert_eq!(place(&t), "D:\\Downloads");
    }

    #[test]
    fn rows_gather_under_their_group_and_keep_their_order() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(crate::i18n::Lang::En);
        let of = |name: &str, cat: Option<&str>| {
            let mut t = torrent(name, Kind::Intake, StateName::Seeding);
            t.category = cat.map(str::to_owned);
            t
        };
        let (a, b, c, d) = (
            of("a", None),
            of("b", Some("Films")),
            of("c", Some("Books")),
            of("d", Some("Films")),
        );
        let sorted = [&d, &a, &b, &c];
        let (rows, group, names) = gather(&sorted, GroupBy::Category, 0);
        assert_eq!(names, ["Books", "Films", "No category"]);
        assert_eq!(group, [0, 1, 1, 2]);
        let order: Vec<&str> = rows.iter().map(|t| t.name.as_str()).collect();
        assert_eq!(order, ["c", "d", "b", "a"]);
        let (rows, group, names) = gather(&sorted, GroupBy::None, 0);
        assert!(group.is_empty() && names.is_empty());
        assert_eq!(rows.len(), 4);
    }

    #[test]
    fn a_folded_group_keeps_its_heading_alone() {
        let g = |n: usize, folded: bool| Group {
            n,
            folded,
            ..Group::default()
        };
        // Three rows shown: two of the first group, one of the last; the middle is folded and
        // the empty one is not there.
        let l = lines(&[g(2, false), g(5, true), g(0, false), g(1, false)], 3);
        assert_eq!(
            l,
            [
                Line::Head(0),
                Line::Row(0),
                Line::Row(1),
                Line::Head(1),
                Line::Head(3),
                Line::Row(2)
            ]
        );
        assert_eq!(line_of(&l, 2), Some(5));
        let plain = lines(&[], 2);
        assert_eq!(plain, [Line::Row(0), Line::Row(1)]);
        assert_eq!(line_of(&plain, 1), Some(1));
    }

    #[test]
    fn days_are_counted_by_the_calendar() {
        let _g = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(crate::i18n::Lang::En);
        let now = 1_800_000_000;
        let mut t = torrent("a", Kind::Intake, StateName::Seeding);
        for (days, want) in [(0, "Today"), (1, "Yesterday"), (3, "Last 7 days"), (12, "Last 30 days"), (90, "Earlier")] {
            t.added_unix = now - days * 86400;
            assert_eq!(group_of(GroupBy::Added, &t, now).1, want);
        }
    }
}
