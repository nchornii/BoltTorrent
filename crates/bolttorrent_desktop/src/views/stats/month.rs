//! «Итоги месяца»: what a calendar month came to, in four facts. How much was sent and received,
//! against the month before; the torrent that gave the most and how many copies that makes; the
//! busiest day. The last finished month is shown first, any other of the daily history from a
//! menu, and `picture` draws the same facts as a picture to share.
//!
//! What is not known is not said. The months are compared only when the history holds the whole
//! of the earlier one; the best torrent is named only where the count by torrent
//! (`bolttorrent_core::MonthGiven`) explains nearly all that the daily totals saw, and no other one
//! could have given more in the rest. How many people it went to is not kept anywhere, so the
//! copies stand for it.

use chrono::{Datelike as _, Days, Months, NaiveDate};
use gpui_kit::component::menu::PopupMenu;
use gpui_kit::{
    AnyElement, Context, DismissEvent, Div, Entity, FontWeight, Hsla,
    InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels, Point,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, anchored, canvas, deferred,
    div, prelude::FluentBuilder as _, px,
};

use bolttorrent_core::MonthGiven;

use crate::theme::Words as _;
use crate::{
    api::Torrent,
    format,
    i18n::{L, Lc, Lf, plural},
    theme::{self, KeyStop as _},
    views::{dialogs::tip, tablo::{anim, meters::{self, Snap}}},
};

use super::{
    StatsView,
    data::{History, Span, change, change_than, month_start},
    ui::Skin,
};

// ---- the words of months ------------------------------------------------------------------------

/// "November" / "Ноябрь".
pub fn month_full(date: NaiveDate) -> &'static str {
    [
        L("January", "Январь"), L("February", "Февраль"), L("March", "Март"), L("April", "Апрель"),
        L("May", "Май"), L("June", "Июнь"), L("July", "Июль"), L("August", "Август"),
        L("September", "Сентябрь"), L("October", "Октябрь"), L("November", "Ноябрь"), L("December", "Декабрь"),
    ][date.month0() as usize]
}

/// "in November" / "в ноябре".
fn month_in(date: NaiveDate) -> String {
    let i = date.month0() as usize;
    [
        L("in January", "в\u{a0}январе"), L("in February", "в\u{a0}феврале"), L("in March", "в\u{a0}марте"),
        L("in April", "в\u{a0}апреле"), L("in May", "в\u{a0}мае"), L("in June", "в\u{a0}июне"),
        L("in July", "в\u{a0}июле"), L("in August", "в\u{a0}августе"), L("in September", "в\u{a0}сентябре"),
        L("in October", "в\u{a0}октябре"), L("in November", "в\u{a0}ноябре"), L("in December", "в\u{a0}декабре"),
    ][i]
    .to_owned()
}

const AFTER_A_DAY: &str = "a month after its day, as in “27 January”";

/// "27 November" / "27 ноября".
pub fn day_full(date: NaiveDate) -> String {
    let i = date.month0() as usize;
    let month = [
        Lc(AFTER_A_DAY, "January", "января"), Lc(AFTER_A_DAY, "February", "февраля"), Lc(AFTER_A_DAY, "March", "марта"), Lc(AFTER_A_DAY, "April", "апреля"),
        Lc(AFTER_A_DAY, "May", "мая"), Lc(AFTER_A_DAY, "June", "июня"), Lc(AFTER_A_DAY, "July", "июля"), Lc(AFTER_A_DAY, "August", "августа"),
        Lc(AFTER_A_DAY, "September", "сентября"), Lc(AFTER_A_DAY, "October", "октября"), Lc(AFTER_A_DAY, "November", "ноября"), Lc(AFTER_A_DAY, "December", "декабря"),
    ][i];
    // translators: A day with the whole name of its month: "27 November".
    Lf!("{day}\u{a0}{month}", "{day}\u{a0}{month}", day = date.day())
}

/// "November 2026" / "Ноябрь 2026".
pub fn title(month: NaiveDate) -> String {
    // translators: A month with its year: "November 2026".
    format::month_year(month_full(month), month)
}

/// "3.2 full copies" / "3,2 полной копии"; None below a tenth of one.
fn copies(n: f64) -> Option<String> {
    if n < 0.1 {
        return None;
    }
    let n = format::ratio(n).trim_end_matches('×').to_owned();
    // "2,0" is two.
    let whole = n.split([',', '.']).nth(1).is_none_or(|part| part.chars().all(|c| c == '0'));
    let digits = n.split([',', '.']).next().unwrap_or_default();
    // Thousands stand apart: "12 340".
    let plain: String = digits.chars().filter(char::is_ascii_digit).collect();
    let word = match plain.parse::<u64>() {
        Ok(k) if whole => plural(
            k,
            ["full copy", "full copies"],
            ["полная копия", "полные копии", "полных копий"],
        ),
        _ if digits == "0" => L("of a copy", "полной копии"),
        _ => L("full copies", "полной копии"),
    };
    Some(format!("{}\u{a0}{word}", if whole { digits } else { &n }))
}

// ---- the facts ----------------------------------------------------------------------------------

/// The torrent that gave the most.
#[derive(Clone, Debug, PartialEq)]
pub struct Top {
    pub hash: String,
    pub name: String,
    pub up: u64,
    /// How many times all its files; None: their size is not known.
    pub copies: Option<f64>,
}

/// Why there is no best torrent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoTop {
    /// Nothing was sent.
    Nothing,
    /// The month came before the count by torrent, or it began in the middle of it.
    NotCounted,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Facts {
    /// The month's first day.
    pub month: NaiveDate,
    /// It is not over yet.
    pub going: bool,
    /// The history begins inside the month, on this day.
    pub from: Option<NaiveDate>,
    pub up: u64,
    pub down: u64,
    /// The month before (while this one goes: as far into it), when the history has it whole.
    pub before: Option<(u64, u64)>,
    pub top: Result<Top, NoTop>,
    /// The day with the most, sent and received.
    pub busiest: Option<(NaiveDate, u64, u64)>,
    /// Sent and received on each day of the month so far; None: before the history.
    pub days: Vec<Option<(u64, u64)>>,
}

/// The months anything moved in, the newest first.
pub fn months(h: &History) -> Vec<NaiveDate> {
    let mut out: Vec<NaiveDate> = Vec::new();
    for (date, day) in h.days.iter().rev() {
        let month = month_start(*date);
        if (day.up > 0 || day.down > 0) && out.last() != Some(&month) {
            out.push(month);
        }
    }
    out
}

/// The month shown before one is chosen: the last that is over, or the first one, still going.
pub fn first_shown(months: &[NaiveDate], today: NaiveDate) -> Option<NaiveDate> {
    let now = month_start(today);
    months.iter().copied().find(|m| *m != now).or(months.first().copied())
}

fn end(month: NaiveDate) -> NaiveDate {
    month + Months::new(1) - Days::new(1)
}

/// Whose the month was: known for sure, and by how much.
fn best(given: Option<&MonthGiven>, up: u64, torrents: &[Torrent]) -> Result<Top, NoTop> {
    if up == 0 {
        return Err(NoTop::Nothing);
    }
    let given = given.ok_or(NoTop::NotCounted)?;
    let first = given.best.first().ok_or(NoTop::NotCounted)?;
    let second = given.best.get(1).map_or(0, |g| g.up);
    // What went out and was counted for nobody may have been anybody's.
    let unknown = up.saturating_sub(given.up);
    if unknown > up / 20 || first.up < second.saturating_add(unknown) {
        return Err(NoTop::NotCounted);
    }
    // The count has its name and size but for one that came down in the file by hash alone.
    let here = || torrents.iter().find(|t| t.info_hash == first.info_hash);
    let name = if first.name.is_empty() {
        here().map(|t| t.name.clone()).ok_or(NoTop::NotCounted)?
    } else {
        first.name.clone()
    };
    let size = if first.size > 0 { first.size } else { here().map_or(0, |t| t.total_bytes) };
    Ok(Top {
        hash: first.info_hash.clone(),
        name,
        up: first.up,
        copies: (size > 0).then(|| first.up as f64 / size as f64),
    })
}

/// The first `days` days of a month, sent and received; the last of them up to this hour of the
/// day when `clock` says so and its hours are known.
fn so_far(h: &History, month: NaiveDate, days: u64) -> (u64, u64) {
    let last = (month + Days::new(days.saturating_sub(1))).min(end(month));
    let whole = h.sum(Span { start: month, end: last });
    let cut = h.day(last).and_then(|d| Some((d, d.hours.as_ref()?)));
    match cut.filter(|_| u64::from(last.day()) == days) {
        Some((d, hours)) => {
            let by = |row: &[u64; 24]| super::data::by_clock(row, h.clock);
            (whole.up - d.up + by(&hours.up).min(d.up), whole.down - d.down + by(&hours.down).min(d.down))
        }
        None => (whole.up, whole.down),
    }
}

pub fn facts(h: &History, given: &[MonthGiven], torrents: &[Torrent], month: NaiveDate) -> Facts {
    let going = month == month_start(h.today);
    let span = Span { start: month, end: end(month).min(h.today) };
    let sum = h.sum(span);
    let earlier = month - Months::new(1);
    let whole = h.first().is_some_and(|first| first <= earlier);
    let before = whole.then(|| {
        if going {
            so_far(h, earlier, u64::from(h.today.day()))
        } else {
            let sum = h.sum(Span { start: earlier, end: end(earlier) });
            (sum.up, sum.down)
        }
    });
    let of_month = given.iter().find(|g| (g.year, g.month) == (month.year(), month.month()));
    let busiest = h.best_day(span, crate::prefs::Flow::All).and_then(|b| {
        let day = h.day(b.date)?;
        Some((b.date, day.up, day.down))
    });
    Facts {
        month,
        going,
        from: h.first().filter(|first| *first > month && span.contains(*first)),
        up: sum.up,
        down: sum.down,
        before,
        top: best(of_month, sum.up, torrents),
        busiest,
        days: span
            .start
            .iter_days()
            .take(span.days() as usize)
            .map(|d| match h.day(d) {
                Some(day) => Some((day.up, day.down)),
                None => h.first().is_some_and(|first| first < d).then_some((0, 0)),
            })
            .collect(),
    }
}

impl Facts {
    /// Against the month before: what changed and against what, and whether it is more; None
    /// when there is nothing whole to compare with.
    pub fn against(&self, now: u64, was: Option<u64>) -> Option<(String, String, bool)> {
        let was = was?;
        let mut than = month_in(self.month - Months::new(1));
        if self.going {
            than += L(" by this day", " к\u{a0}этому числу");
        }
        Some(match change(now as f64, was as f64).filter(|_| now > 0) {
            Some(share) => {
                let (what, than) = change_than(share, &than);
                (what, than, share >= 0.005)
            }
            // translators: What the month before had, when nothing was there: "nothing in March".
            None if was == 0 => (String::new(), Lf!("nothing {than}", "{than} ничего"), false),
            // translators: What the month before had: "41 GB in March".
            None => (String::new(), Lf!("{size} {than}", "{than} {size}", size = format::bytes(was)), false),
        })
    }

    pub fn sent(&self) -> Option<(String, String, bool)> {
        self.against(self.up, self.before.map(|b| b.0))
    }

    pub fn received(&self) -> Option<(String, String, bool)> {
        self.against(self.down, self.before.map(|b| b.1))
    }

    /// "41 GB" and "3.2 full copies" of it, for where they stand apart.
    pub fn top_parts(&self) -> Option<(String, String)> {
        let top = self.top.as_ref().ok()?;
        // translators: Beside a size, how many full copies of the torrent that is: "that is 3.2 full copies".
        Some((format::bytes(top.up), Lf!("that is {n}", "это {n}", n = top.copies.and_then(copies)?)))
    }

    /// "41 GB, that is 3.2 full copies".
    pub fn top_words(&self) -> String {
        match &self.top {
            Ok(t) => match t.copies.and_then(copies) {
                Some(n) => Lf!("{size}, that is {n}", "{size}, это {n}", size = format::bytes(t.up)),
                None => format::bytes(t.up),
            },
            Err(NoTop::Nothing) => L("nothing was sent", "ничего не отдано").to_owned(),
            Err(NoTop::NotCounted) => L(
                "not counted by torrent that month",
                "по раздачам тогда не считали",
            )
            .to_owned(),
        }
    }
}

// ---- the tile -----------------------------------------------------------------------------------

/// The menu of months and what was chosen in it.
#[derive(Default)]
pub struct MonthPick {
    /// None: the last month that is over.
    pub month: Option<NaiveDate>,
    menu: Option<(Entity<PopupMenu>, Subscription)>,
    gone: Option<Entity<PopupMenu>>,
    at: std::rc::Rc<std::cell::Cell<gpui_kit::Bounds<Pixels>>>,
}

impl StatsView {
    fn open_months(&mut self, all: Vec<NaiveDate>, shown: NaiveDate, window: &mut Window, cx: &mut Context<Self>) {
        let now = month_start(crate::clock::local().date_naive());
        let me = cx.entity().downgrade();
        let menu = PopupMenu::build(window, cx, move |mut menu, _, _| {
            for month in all {
                let me = me.clone();
                let label = if month == now {
                    Lf!("{month}, so far", "{month}, пока", month = title(month))
                } else {
                    title(month)
                };
                let tick = theme::menu_icon(None, month == shown);
                menu = menu.item(theme::menu_item(label).icon(tick).checked(month == shown).on_click(
                    move |_, _, cx| {
                        let _ = me.update(cx, |this, cx| {
                            this.month.month = Some(month);
                            cx.notify();
                        });
                    },
                ));
            }
            menu.min_w(px(180.)).max_h(px(320.)).scrollable(true)
        });
        let back = window.focused(cx);
        let sub = cx.subscribe_in(&menu, window, move |this, _, _: &DismissEvent, window, cx| {
            this.month.gone = this.month.menu.take().map(|(menu, _)| menu);
            if let Some(back) = &back {
                window.focus(back, cx);
            }
            cx.notify();
        });
        window.focus(&gpui_kit::Focusable::focus_handle(menu.read(cx), cx), cx);
        self.month.gone = None;
        self.month.menu = Some((menu, sub));
        cx.notify();
    }

    /// The tile is about to be another one, or gone: its menu goes at once.
    pub(super) fn drop_months(&mut self) {
        (self.month.menu, self.month.gone) = (None, None);
    }

    /// Esc: the menu goes first.
    pub(super) fn close_months(&mut self, cx: &mut Context<Self>) -> bool {
        let Some((menu, _)) = &self.month.menu else {
            return false;
        };
        menu.update(cx, |_, cx| cx.emit(DismissEvent));
        true
    }

    fn months_layer(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let v = anim::pop(window, cx, "stats-months", self.month.menu.is_some());
        if v.is_none() {
            self.month.gone = None;
        }
        let live = self.month.menu.as_ref().map(|(menu, _)| (menu.clone(), true));
        let (menu, live) = live.or(self.month.gone.clone().map(|menu| (menu, false)))?;
        let b = self.month.at.get();
        let at: Point<Pixels> = gpui_kit::point(b.left(), b.bottom() + px(4.));
        let card = div()
            .relative()
            .debug_selector(|| "stats-months".into())
            .child(menu)
            .when(!live, |d| {
                d.child(div().id("stats-months-gone").cover().occlude())
            });
        Some(
            deferred(
                anchored()
                    .position(at)
                    .snap_to_window_with_margin(px(8.))
                    .child(anim::popped(card, v?, false)),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}

/// One fact: what it is, the thing itself, and a word on it.
fn fact(label: &'static str, main: AnyElement, note: Div, skin: &Skin) -> Div {
    let p = &skin.p;
    div()
        .flex_1()
        .flex_basis(px(0.))
        .min_w_0()
        .col()
        .child(
            div()
                .text(11.5, 16.)
                .text_color(p.text_3)
                .whitespace_nowrap()
                .child(label),
        )
        .child(main)
        .child(
            note.min_h(theme::fs(15.))
                .text(11.5, 15.)
                .text_color(p.text_2),
        )
}

/// The days of the month as bars, the busiest one in full ink, with the numbers of the first, the
/// busiest and the last under them.
fn bars(f: &Facts, skin: &Skin) -> Div {
    let p = &skin.p;
    let n = end(f.month).day() as usize;
    let values: Vec<Option<u64>> = f.days.iter().map(|d| d.map(|(up, down)| up + down)).collect();
    let top = values.iter().flatten().copied().max().unwrap_or(0).max(1) as f32;
    let busy = f.busiest.map(|(d, ..)| d.day0() as usize);
    let (ink, off) = (skin.accent, skin.off());
    let rest = ink.opacity(ink.a * 0.42);
    let picture = canvas(
        |_, _, _| {},
        move |b, (), window, _| {
            let snap = Snap::new(window);
            let (left, w) = (b.origin.x.as_f32(), b.size.width.as_f32());
            let (y0, h) = (b.origin.y.as_f32(), b.size.height.as_f32());
            for i in 0..n {
                let (x0, x1) = meters::span(snap, left, w, i, n, 3.);
                let v = values.get(i).copied().flatten();
                let tall = match v {
                    Some(v) if v > 0 => (h * v as f32 / top).max(2.),
                    _ => 2.,
                };
                let color = match v {
                    Some(v) if v > 0 => if busy == Some(i) { ink } else { rest },
                    Some(_) => off,
                    // The days to come, and those before the history.
                    None => off.opacity(off.a * 0.5),
                };
                snap.rect(window, [x0, y0 + h - tall, x1, y0 + h], [2., 2., 0., 0.], color);
            }
        },
    )
    .size_full();
    // The numbers that would run into the busiest day's are left out.
    let near = |i: usize| busy.is_some_and(|b| b != i && b.abs_diff(i) < 3);
    let marks: Vec<usize> = [(!near(0)).then_some(0), busy, (!near(n - 1)).then_some(n - 1)]
        .into_iter()
        .flatten()
        .collect();
    let number = |i: usize, color: Hsla| {
        div()
            .absolute()
            .top_0()
            .left(gpui_kit::relative(i as f32 / n as f32))
            .w(gpui_kit::relative(1. / n as f32))
            .flex()
            .justify_center()
            .whitespace_nowrap()
            .text_color(color)
            .child((i + 1).to_string())
    };
    div()
        .flex_1()
        .col()
        .gap(px(4.))
        .child(div().flex_1().min_h(px(40.)).child(picture))
        .child(
            div()
                .relative()
                .h(theme::fs(13.))
                .text(10.5, 13.)
                .children(marks.into_iter().map(|i| {
                    number(i, if busy == Some(i) { p.text_2 } else { p.text_3 })
                })),
        )
}

pub fn tile(
    this: &mut StatsView,
    h: &History,
    given: &[MonthGiven],
    torrents: &[Torrent],
    skin: &Skin,
    window: &mut Window,
    cx: &mut Context<StatsView>,
) -> Option<Div> {
    let p = &skin.p;
    let all = months(h);
    let chosen = this.month.month.filter(|m| all.contains(m));
    let month = chosen.or_else(|| first_shown(&all, h.today))?;
    let f = facts(h, given, torrents, month);
    let layer = this.months_layer(window, cx);
    let (hover, press) = (p.raise_2, p.raise_3);
    let word = |id: &'static str| {
        div()
            .id(id)
            .debug_selector(move || id.into())
            .relative()
            .flex_shrink_0()
            .h(theme::fs(22.))
            .px(px(7.))
            .rounded(theme::r(6.))
            .row(4.)
            .text_size(theme::fs(12.))
            .text_color(p.text_2)
            .whitespace_nowrap()
            .cursor_pointer()
            .key_stop()
            .hover(move |s| s.bg(hover).text_color(p.text))
            .active(move |s| s.bg(press))
    };
    let at = this.month.at.clone();
    let several = all.len() > 1;
    let which = word("stats-month")
        .child(canvas(move |b, _, _| at.set(b), |_, (), _, _| {}).cover())
        .child(title(month))
        .when(several, |d| {
            d.child(theme::svg_icon_inherit("chevron-down", 12.)).on_click(cx.listener(
                move |this, _, window, cx| this.open_months(all.clone(), month, window, cx),
            ))
        });
    let picture = word("stats-month-picture")
        .mr(px(-7.))
        .child(theme::svg_icon_inherit("image", 16.))
        .child(L("Picture", "Картинка"))
        // Not over the dialog it opens, while the pointer still stands where it pressed.
        .when(!this.model.read(cx).modal_open(), |d| {
            d.tooltip(tip(L(
                "The month as a picture to copy or save",
                "Итоги картинкой: скопировать или сохранить",
            )))
        })
        .on_click({
            let (model, docked) = (this.model.clone(), this.docked);
            move |_, _, cx| {
                model.update(cx, |m, cx| m.open_month_picture(Some(month), cx));
                if !docked {
                    crate::views::mini::show_main(cx);
                }
            }
        });
    let state = if f.going {
        Some(L("still going", "ещё идёт").to_owned())
    } else {
        f.from.map(|from| Lf!("since {day}", "с {day}", day = format::day_month(from)))
    };
    let title = div()
        .row(4.)
        .child(
            div()
                .text_size(theme::fs(12.5))
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(p.text)
                .whitespace_nowrap()
                .child(L("Month in review", "Итоги месяца")),
        )
        .child(which);

    let figure = |v: u64| {
        let (n, unit) = super::split_unit(format::bytes(v));
        div()
            .flex()
            .items_baseline()
            .gap(px(4.))
            .h(theme::fs(30.))
            .whitespace_nowrap()
            .child(
                div()
                    .text(22., 30.)
                    .font_family(theme::font_display())
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(n),
            )
            .child(div().text_size(theme::fs(12.)).text_color(p.text_2).child(unit))
            .into_any_element()
    };
    let changed = |c: Option<(String, String, bool)>, total: u64, good: bool| match c {
        Some((what, than, more)) => {
            let color = if more && good { skin.accent } else { p.text };
            div().child(crate::views::dialogs::rich(
                &[(&what, Some((color, FontWeight::MEDIUM))), (&than, None)],
                p.text_2,
            ))
        }
        None => div().child(match f.days.iter().flatten().count() {
            0 | 1 => L("the first day of the history", "первый день истории").to_owned(),
            n => Lf!("≈ {size} a day", "≈ {size} в день", size = format::bytes(total / n as u64)),
        }),
    };
    let named = |id: &'static str, text: String, blank: bool| {
        div()
            .id(id)
            .h(theme::fs(22.))
            .text(14., 22.)
            .font_weight(FontWeight::SEMIBOLD)
            .text_color(if blank { p.faint } else { p.text })
            .truncate()
            .child(text.clone())
            .when(!blank, |d| d.tooltip(tip(text)))
            .into_any_element()
    };
    let top = match &f.top {
        Ok(t) => named("stats-month-top", t.name.clone(), false),
        Err(_) => named("stats-month-top", "—".into(), true),
    };
    let (busy, busy_words) = match f.busiest {
        Some((day, up, down)) => (
            named("stats-month-day", day_full(day), false),
            format!("↑ {}   ↓ {}", format::bytes(up), format::bytes(down)),
        ),
        None => (named("stats-month-day", "—".into(), true), String::new()),
    };
    let pair = |a: Div, b: Div| div().flex().gap(px(20.)).child(a).child(b);
    Some(
        skin.panel()
            .debug_selector(|| "stats-month-card".into())
            .child(skin.head_of(title.into_any_element(), state, Some(div().child(picture))))
            .child(
                div()
                    .mt(px(4.))
                    .flex_1()
                    .col()
                    .gap(px(12.))
                    .child(pair(
                        fact(L("Sent", "Отдано"), figure(f.up), changed(f.sent(), f.up, true), skin),
                        fact(
                            L("Received", "Скачано"),
                            figure(f.down),
                            changed(f.received(), f.down, false),
                            skin,
                        ),
                    ))
                    .child(pair(
                        fact(
                            L("Best torrent", "Лучшая раздача"),
                            top,
                            div().child(f.top_words()),
                            skin,
                        ),
                        fact(
                            L("Busiest day", "Самый активный день"),
                            busy,
                            div().child(busy_words),
                            skin,
                        ),
                    ))
                    .child(bars(&f, skin)),
            )
            .children(layer),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::DayTotal,
        format::parse_ymd,
        i18n::{Lang, TEST_LOCK, set_lang},
    };
    use bolttorrent_core::{BestGiven, DailyArchive, DayHours};

    fn date(s: &str) -> NaiveDate {
        parse_ymd(s).unwrap()
    }

    fn day(d: &str, up: u64, down: u64) -> DayTotal {
        DayTotal { date: d.into(), up, down, ..DayTotal::default() }
    }

    fn given(year: i32, month: u32, up: u64, best: &[(&str, u64, u64)]) -> MonthGiven {
        MonthGiven {
            year,
            month,
            up,
            best: best
                .iter()
                .map(|(name, size, up)| BestGiven {
                    info_hash: name.to_lowercase(),
                    name: (*name).to_owned(),
                    size: *size,
                    up: *up,
                })
                .collect(),
        }
    }

    #[test]
    fn a_month_is_told_against_the_one_before() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        let archive = DailyArchive::default();
        let days = [
            day("2026-10-01", 40, 0),
            day("2026-10-30", 60, 10),
            day("2026-11-02", 18, 30),
            day("2026-11-27", 100, 3),
            day("2026-12-05", 7, 0),
        ];
        let h = History::new(&days, &archive, date("2026-12-22"));
        assert_eq!(months(&h), ["2026-12-01", "2026-11-01", "2026-10-01"].map(date));
        assert_eq!(first_shown(&months(&h), h.today), Some(date("2026-11-01")));
        let g = [given(2026, 11, 118, &[("Kino", 20, 64), ("Song", 1, 30)])];
        let f = facts(&h, &g, &[], date("2026-11-01"));
        assert_eq!((f.up, f.down, f.before), (118, 33, Some((100, 10))));
        assert_eq!(f.busiest, Some((date("2026-11-27"), 100, 3)));
        assert_eq!((f.days.len(), f.days[1], f.days[2]), (30, Some((18, 30)), Some((0, 0))));
        let (what, than, more) = f.sent().unwrap();
        assert_eq!(format!("{what}{than}"), "на\u{a0}18\u{a0}% больше, чем в\u{a0}октябре");
        assert!(more);
        assert_eq!(f.top.as_ref().unwrap().name, "Kino");
        assert_eq!(f.top_words(), "64\u{a0}Б, это 3,2\u{a0}полной копии");
        // October is the first month: there is none to compare it with.
        assert_eq!(facts(&h, &g, &[], date("2026-10-01")).before, None);
        assert_eq!(facts(&h, &g, &[], date("2026-10-01")).top, Err(NoTop::NotCounted));
        set_lang(Lang::En);
        let (what, than, _) = f.sent().unwrap();
        assert_eq!(format!("{what}{than}"), "18% more than in October");
        assert_eq!(f.top_words(), "64\u{a0}B, that is 3.2\u{a0}full copies");
        assert_eq!(day_full(date("2026-11-27")), "27\u{a0}November");
    }

    /// The month that goes on is held against as many days of the one before, up to this hour.
    #[test]
    fn a_month_still_going_is_compared_as_far() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let archive = DailyArchive::default();
        let mut days = [
            day("2026-11-01", 10, 0),
            day("2026-11-05", 24, 0),
            day("2026-11-20", 500, 0),
            day("2026-12-05", 40, 0),
        ];
        days[1].hours = Some(DayHours { up: [1; 24], down: [0; 24] });
        let h = History::new(&days, &archive, date("2026-12-05")).at(12.);
        let f = facts(&h, &[], &[], date("2026-12-01"));
        assert!(f.going);
        assert_eq!(f.before, Some((22, 0)));
        assert_eq!(f.sent().unwrap().1, " than in November by this day");
        // The history begins in the middle of the month: the card says so, and compares nothing.
        let h = History::new(&days[1..], &archive, date("2026-12-05"));
        let f = facts(&h, &[], &[], date("2026-11-01"));
        assert_eq!((f.from, f.before, f.sent()), (Some(date("2026-11-05")), None, None));
        assert_eq!((f.days[3], f.days[4], f.days[5]), (None, Some((24, 0)), Some((0, 0))));
        assert_eq!(facts(&h, &[], &[], date("2026-12-01")).before, None);
        // The only month there is, is the one going on.
        let h = History::new(&days[3..], &archive, date("2026-12-05"));
        assert_eq!(first_shown(&months(&h), h.today), Some(date("2026-12-01")));
    }

    /// The best torrent is named only when nothing uncounted could change it.
    #[test]
    fn the_best_torrent_is_sure_or_not_named() {
        let best = |up, g: &MonthGiven| super::best(Some(g), up, &[]).map(|t| t.name);
        let g = given(2026, 11, 97, &[("A", 0, 50), ("B", 0, 47)]);
        assert_eq!(best(97, &g).as_deref(), Ok("A"));
        assert_eq!(best(100, &g).as_deref(), Ok("A"), "three are nobody's, and three are the lead");
        assert_eq!(best(101, &g), Err(NoTop::NotCounted), "four could have been B's");
        let g = given(2026, 11, 90, &[("A", 0, 80), ("B", 0, 1)]);
        assert_eq!(best(100, &g), Err(NoTop::NotCounted), "a tenth is not known: 80 would be a lie");
        assert_eq!(super::best(None, 5, &[]), Err(NoTop::NotCounted));
        assert_eq!(super::best(None, 0, &[]), Err(NoTop::Nothing));
        // A torrent whose size is not known has no copies, and a crumb of one is not told.
        let g = given(2026, 11, 50, &[("A", 0, 50)]);
        assert_eq!(super::best(Some(&g), 50, &[]).unwrap().copies, None);
        assert_eq!(copies(0.04), None);
    }

    #[test]
    fn copies_read_as_words() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        let said = |n: f64| copies(n).unwrap().replace('\u{a0}', " ");
        assert_eq!(said(1.), "1 полная копия");
        assert_eq!(said(3.2), "3,2 полной копии");
        assert_eq!(said(0.4), "0,4 полной копии");
        assert_eq!(said(2.), "2 полные копии");
        assert_eq!(said(25.), "25 полных копий");
        set_lang(Lang::En);
        assert_eq!(said(1.), "1 full copy");
        assert_eq!(said(0.4), "0.4 of a copy");
    }
}
