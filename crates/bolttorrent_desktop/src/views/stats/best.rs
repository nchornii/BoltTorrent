//! The list of the best: the torrents one by one, or what they make together by category and by
//! tracker, ranked by what was sent or received, by ratio or by time. What was sent follows the
//! page's period as far back as it is kept by torrent (30 days); the rest is of all time, and the
//! caption says which. A torrent's row opens it in the list.
//!
//! The rows are worked out once a snapshot (`Best::rows`): the page is drawn at every move of the
//! pointer, and a list may have thousands of torrents.

use std::{collections::HashMap, sync::Arc};

use gpui_kit::{
    AnyElement, Context, Div, FontWeight, Hsla, InteractiveElement as _, IntoElement as _,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::theme::Words as _;
use crate::{
    api::{GivenBy, Kind, Snapshot, Torrent},
    format,
    i18n::{L, Lf, Lang, lang},
    prefs::Flow,
    theme::{self, KeyStop as _},
    views::{dialogs::tip, tablo::meters},
};

use super::{
    StatsView,
    data::{self, Group, History, Period, Rank},
    tiles::quiet,
    ui::{Skin, em, segmented},
};

/// The rows of the list; up to `FEW` torrents have the room for a line about themselves each.
const TOP: usize = 6;
const FEW: usize = 4;

#[derive(Clone, Debug, PartialEq)]
struct Row {
    /// The torrent it opens.
    hash: Option<String>,
    kind: Option<Kind>,
    name: String,
    /// The name is of a thing that has one ("No category" is not).
    named: bool,
    /// How many torrents it stands for.
    count: Option<u32>,
    about: String,
    value: String,
    /// Its bar, a share of the first one's.
    share: f32,
}

/// What the rows were made for.
#[derive(Clone)]
struct Of {
    snap: Option<Arc<Snapshot>>,
    given: Arc<GivenBy>,
    group: Group,
    rank: Rank,
    flow: Flow,
    period: Period,
    lang: Lang,
}

impl Of {
    fn same(&self, o: &Of) -> bool {
        let snap = match (&self.snap, &o.snap) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (a, b) => a.is_none() && b.is_none(),
        };
        snap && Arc::ptr_eq(&self.given, &o.given)
            && (self.group, self.rank, self.flow, self.period, self.lang)
                == (o.group, o.rank, o.flow, o.period, o.lang)
    }
}

/// The list's choice, and its rows as they were last worked out.
#[derive(Default)]
pub struct Best {
    pub group: Group,
    pub rank: Rank,
    made: Option<(Of, Rows)>,
}

#[derive(Clone, Default)]
struct Rows {
    /// The ways to group that tell something.
    groups: Vec<Group>,
    list: Vec<Row>,
    /// What the rows are left out: how many.
    more: usize,
}

/// The ways to rank by what `flow` tells of; a category has no time of its own.
fn ranks(flow: Flow, group: Group) -> Vec<Rank> {
    let all = Rank::of(flow).iter().copied();
    all.filter(|r| group == Group::Torrent || *r != Rank::Seeding).collect()
}

fn value(rank: Rank, v: f64) -> String {
    match rank {
        Rank::Uploaded | Rank::Downloaded => format::bytes(v as u64),
        Rank::Ratio => format::ratio(v),
        Rank::Seeding => format::duration(v as u64),
    }
}

/// What a torrent of a short list says under its name: what the ranking does not.
fn about(t: &Torrent, rank: Rank, flow: Flow) -> String {
    if flow == Flow::Down {
        return match t.finished_unix.filter(|_| t.finished) {
            Some(at) => Lf!("finished {day}", "скачан {day}", day = format::day_month(format::local(at).date_naive())),
            None if t.finished => L("finished", "скачан").to_owned(),
            None => Lf!(
                "{share} done",
                "{share} готово",
                share = format::percent(t.progress_bytes as f64 / t.selected_bytes.max(1) as f64),
            ),
        };
    }
    let mut parts = Vec::new();
    if rank != Rank::Uploaded {
        parts.push(Lf!("sent {size}", "отдано {size}", size = format::bytes(t.uploaded_bytes)));
    }
    if rank != Rank::Ratio {
        parts.push(Lf!("ratio {ratio}", "рейтинг {ratio}", ratio = format::ratio(crate::present::copies(t))));
    }
    if rank != Rank::Seeding && t.seeding_secs > 0 {
        parts.push(Lf!("seeding for {time}", "раздаётся {time}", time = format::duration(t.seeding_secs)));
    }
    parts.join(" · ")
}

/// Which of `GivenBy::days` tells what was sent in the period; None: it is not kept that far
/// back by torrent.
fn kept(period: Period) -> Option<usize> {
    match period {
        Period::Day => Some(0),
        Period::Week => Some(1),
        Period::Month => Some(2),
        Period::Year | Period::All => None,
    }
}

fn make(of: &Of) -> Rows {
    let torrents = of.snap.as_deref().map_or(&[][..], |s| s.torrents.as_slice());
    let given: Option<&HashMap<String, u64>> = kept(of.period).map(|i| &of.given.days[i].by);
    let row = |name: String, v: f64, max: f64| Row {
        hash: None,
        kind: None,
        name,
        named: true,
        count: None,
        about: String::new(),
        value: value(of.rank, v),
        share: (v / max) as f32,
    };
    let (list, more) = if of.group == Group::Torrent {
        let top = data::top(torrents, of.rank, given, TOP);
        let max = top.first().map_or(1., |(_, v)| *v);
        let few = top.len() <= FEW;
        let list = top
            .into_iter()
            .map(|(t, v)| Row {
                hash: Some(t.info_hash.clone()),
                kind: Some(t.kind),
                about: if few { about(t, of.rank, of.flow) } else { String::new() },
                ..row(t.name.clone(), v, max)
            })
            .collect();
        (list, 0)
    } else {
        let all = data::groups(torrents, of.group, of.rank, given);
        let max = all.first().map_or(1., |r| r.value);
        let list = all
            .iter()
            .take(TOP)
            .map(|r| Row {
                named: r.name.is_some(),
                count: Some(r.torrents),
                ..row(
                    r.name.clone().unwrap_or_else(|| match of.group {
                        Group::Tracker => L("No tracker (DHT)", "Без трекера (DHT)").to_owned(),
                        _ => L("No category", "Без категории").to_owned(),
                    }),
                    r.value,
                    max,
                )
            })
            .collect();
        (list, all.len().saturating_sub(TOP))
    };
    Rows {
        groups: Group::ALL.into_iter().filter(|g| g.telling(torrents)).collect(),
        list,
        more,
    }
}

/// Of when the numbers are: of the period, or of all time.
fn caption(of: &Of, h: &History) -> String {
    let all_time = L("all time", "за всё время").to_owned();
    if of.rank != Rank::Uploaded {
        return all_time;
    }
    let Some(i) = kept(of.period) else {
        return all_time;
    };
    // Counted by torrent only since a day inside the period, while the history is older.
    let since = of.given.days[i].since_unix.map(|at| format::local(at).date_naive());
    if let Some(since) = since.filter(|since| {
        *since > h.span(of.period).start && h.first().is_some_and(|first| first < *since)
    }) {
        return Lf!("since {day}", "с {day}", day = format::day_month(since));
    }
    match of.period {
        Period::Day => L("today", "сегодня").to_owned(),
        p => Lf!("last {label}", "за {label}", label = p.label()),
    }
}

fn nothing(of: &Of) -> &'static str {
    match of.rank {
        Rank::Seeding => L("Nothing has seeded yet.", "Пока ничего не раздавалось."),
        Rank::Downloaded => L(
            "Nothing in the list was downloaded with BoltTorrent.",
            "В\u{a0}списке нет ничего, что скачано в\u{a0}BoltTorrent.",
        ),
        Rank::Uploaded if kept(of.period).is_some() => quiet(of.period, Flow::Up),
        _ => L("No uploads yet.", "Пока ничего не отдано."),
    }
}

/// The titles of the card as words side by side, the one shown in full ink: «Торренты
/// Категории  Трекеры».
fn titles(groups: &[Group], on: Group, skin: &Skin, cx: &mut Context<StatsView>) -> Div {
    let p = &skin.p;
    let hover = p.text;
    div().flex().gap(px(4.)).mx(px(-6.)).children(groups.iter().map(|&g| {
        let id = format!("stats-by-{}", g as usize);
        div()
            .id(SharedString::from(id.clone()))
            .debug_selector(move || id)
            .px(px(6.))
            .py(px(1.))
            .rounded(theme::r(6.))
            .text_size(theme::fs(12.5))
            .font_weight(FontWeight::SEMIBOLD)
            .whitespace_nowrap()
            .key_stop()
            .text_color(if g == on { p.text } else { p.text_3 })
            .when(g != on, |d| {
                d.cursor_pointer()
                    .hover(move |s| s.text_color(hover))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.best.group = g;
                        cx.notify();
                    }))
            })
            .child(g.label())
    }))
}

#[allow(clippy::too_many_arguments)]
pub fn card(
    this: &mut StatsView,
    (snap, given): (Option<Arc<Snapshot>>, Arc<GivenBy>),
    h: &History,
    period: Period,
    flow: Flow,
    skin: &Skin,
    window: &mut Window,
    cx: &mut Context<StatsView>,
) -> Div {
    let p = &skin.p;
    let best = &mut this.best;
    let wanted = |best: &Best, group| {
        let choices = ranks(flow, group);
        let on = choices.iter().position(|r| *r == best.rank).unwrap_or(0);
        (choices, on)
    };
    let (mut choices, mut on) = wanted(best, best.group);
    let mut of = Of { snap, given, group: best.group, rank: choices[on], flow, period, lang: lang() };
    let rows = match &best.made {
        Some((was, rows)) if was.same(&of) => rows.clone(),
        _ => {
            let mut rows = make(&of);
            // The last category went while the list was by category.
            if !rows.groups.contains(&of.group) {
                best.group = Group::Torrent;
                (choices, on) = wanted(best, best.group);
                (of.group, of.rank) = (best.group, choices[on]);
                rows = make(&of);
            }
            best.made = Some((of.clone(), rows.clone()));
            rows
        }
    };
    let group = of.group;

    let tabs = (choices.len() > 1).then(|| {
        let choices = choices.clone();
        segmented(
            "stats-rank",
            choices.iter().map(|r| r.label()).collect(),
            on,
            true,
            skin,
            window,
            cx,
            move |this, i, cx| {
                this.best.rank = choices[i];
                cx.notify();
            },
        )
    });
    let said = caption(&of, h);
    let head = if rows.groups.len() > 1 {
        // Of when the numbers are has to be read: the switch goes to a line of its own rather
        // than the words away.
        let when = div()
            .flex_1()
            .text_size(theme::fs(11.5))
            .text_color(p.text_3)
            .whitespace_nowrap()
            .child(said);
        div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_x(px(8.))
            .gap_y(px(6.))
            .min_h(px(22.))
            .child(titles(&rows.groups, group, skin, cx))
            .child(when)
            .children(tabs.map(|d| d.my(px(-2.))))
    } else {
        let title = match flow {
            Flow::All => L("Torrents", "Раздачи"),
            Flow::Up => L("Top uploads", "Лучшие раздачи"),
            Flow::Down => L("Biggest downloads", "Самые большие загрузки"),
        };
        skin.head(title, Some(said), tabs)
    };
    let color = skin.ink(if of.rank == Rank::Downloaded { Flow::Down } else { Flow::Up });
    let empty = rows.list.is_empty().then(|| skin.empty(nothing(&of)));
    let full = rows.list.len() >= TOP - 1;
    let docked = this.docked;
    let list: Vec<AnyElement> = rows
        .list
        .into_iter()
        .enumerate()
        .map(|(i, r)| line(i, r, of.rank, color, docked, skin, cx))
        .collect();
    let more = (rows.more > 0).then(|| {
        div()
            .text_size(theme::fs(11.5))
            .text_color(p.text_3)
            .child(Lf!("and {more} more", "и ещё {more}", more = rows.more))
    });
    skin.panel().debug_selector(|| "stats-best".into()).child(head).child(
        div()
            .flex_1()
            .col()
            .gap(px(5.))
            // A full list spreads over the height it shares with its neighbour.
            .when(full, |d| d.justify_between())
            .children(empty)
            .children(list)
            .children(more),
    )
}

/// A row: the name and the number, and under both a bar as wide as the card: a share of a
/// hundredth is still a mark.
fn line(
    i: usize,
    r: Row,
    rank: Rank,
    color: Hsla,
    docked: bool,
    skin: &Skin,
    cx: &mut Context<StatsView>,
) -> AnyElement {
    let p = &skin.p;
    let dot = r.kind.map(|kind| match kind {
        Kind::Air if !skin.classic => skin.air,
        Kind::Intake if !skin.classic => skin.intake,
        kind => p.accent(kind).0,
    });
    let hover = p.raise;
    let long = r.name.clone();
    div()
        .id(SharedString::from(format!("stats-best-{i}")))
        .debug_selector(move || format!("stats-best-{i}"))
        .col()
        .gap(px(4.))
        .px(px(6.))
        .mx(px(-6.))
        .py(px(3.))
        .rounded(theme::r(6.))
        .text_size(theme::fs(12.))
        .child(
            div()
                .row(8.)
                // The dot tells the network: without Air there is one, and downloads have one.
                .when_some(dot.filter(|_| skin.split && rank != Rank::Downloaded), |d, dot| {
                    d.child(div().size(px(7.)).rounded_full().flex_shrink_0().bg(dot))
                })
                .child(
                    div()
                        .id(SharedString::from(format!("stats-best-name-{i}")))
                        .min_w_0()
                        .overflow_hidden()
                        .text_ellipsis()
                        .whitespace_nowrap()
                        .text_color(if r.named { p.text } else { p.text_2 })
                        .child(r.name)
                        .tooltip(tip(long)),
                )
                .children(r.count.map(|n| {
                    div().flex_shrink_0().text_color(p.text_3).child(n.to_string())
                }))
                .child(div().flex_1())
                .child(
                    skin.tnum()
                        .min_w(em(12., 4.))
                        .flex_shrink_0()
                        .text_right()
                        .whitespace_nowrap()
                        .font_weight(FontWeight::MEDIUM)
                        .text_color(p.text)
                        .child(r.value),
                ),
        )
        .child(meters::meter(r.share, 3., color, p.piece_miss).w_full())
        .when(!r.about.is_empty(), |d| {
            d.child(
                div()
                    .text_size(theme::fs(11.))
                    .text_color(p.text_3)
                    .truncate()
                    .child(r.about),
            )
        })
        .when_some(r.hash, |d, hash| {
            d.cursor_pointer()
                .key_stop()
                .hover(move |s| s.bg(hover))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let hash = hash.clone();
                    this.model.update(cx, |m, cx| m.show_torrent(&hash, cx));
                    if !docked {
                        crate::views::mini::show_main(cx);
                    }
                }))
        })
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::{Backend as _, StateName, demo::{DemoBackend, DemoOptions}},
        i18n::{TEST_LOCK, set_lang},
    };
    use bolttorrent_core::GivenDays;

    fn torrents(n: usize) -> Arc<Snapshot> {
        let list: Vec<Torrent> = (0..n)
            .map(|i| {
                let mut t = crate::views::list::sort::tests::torrent(
                    &format!("t{i}"),
                    Kind::Intake,
                    StateName::Seeding,
                );
                t.uploaded_bytes = 1000 - i as u64 % 1000;
                t.category = (i % 9 > 0).then(|| format!("c{}", i % 9));
                t
            })
            .collect();
        let demo = DemoBackend::without_clock(DemoOptions::default());
        let mut s = futures::FutureExt::now_or_never(demo.snapshot())
            .expect("the demo answers at once")
            .unwrap();
        s.torrents = list;
        Arc::new(s)
    }

    fn of(snap: &Arc<Snapshot>, given: &Arc<GivenBy>) -> Of {
        Of {
            snap: Some(snap.clone()),
            given: given.clone(),
            group: Group::Torrent,
            rank: Rank::Uploaded,
            flow: Flow::All,
            period: Period::All,
            lang: lang(),
        }
    }

    /// The list of a period is of what went out in it, the one of all time of the torrents' own
    /// totals; the rest of the categories is counted.
    #[test]
    fn the_rows_follow_the_period() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let snap = torrents(40);
        let week = GivenDays { by: [("t7".to_owned(), 80), ("t3".to_owned(), 20)].into(), since_unix: Some(1) };
        let given = Arc::new(GivenBy { days: [GivenDays::default(), week, GivenDays::default()], ..GivenBy::default() });
        let names = |of: &Of| make(of).list.into_iter().map(|r| r.name).collect::<Vec<_>>();
        let all = of(&snap, &given);
        assert_eq!(names(&all), ["t0", "t1", "t2", "t3", "t4", "t5"]);
        let week = Of { period: Period::Week, ..all.clone() };
        assert_eq!(names(&week), ["t7", "t3"]);
        assert_eq!(make(&week).list[1].share, 0.25);
        assert!(!make(&week).list[0].about.is_empty(), "two have the room for a word each");
        assert!(names(&Of { period: Period::Day, ..all.clone() }).is_empty());
        let by = make(&Of { group: Group::Category, ..all.clone() });
        assert_eq!((by.list.len(), by.more), (TOP, 3));
        assert_eq!(by.groups, [Group::Torrent, Group::Category], "no tracker to group by");
    }

    #[test]
    fn the_same_snapshot_is_not_worked_out_twice() {
        let (a, b) = (torrents(3), torrents(3));
        let given = Arc::new(GivenBy::default());
        assert!(of(&a, &given).same(&of(&a, &given)));
        assert!(!of(&a, &given).same(&of(&b, &given)));
        assert!(!of(&a, &given).same(&Of { rank: Rank::Ratio, ..of(&a, &given) }));
        assert!(!of(&a, &given).same(&of(&a, &Arc::new(GivenBy::default()))));
    }
}
