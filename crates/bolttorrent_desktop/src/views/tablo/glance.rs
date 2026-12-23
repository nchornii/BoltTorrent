//! What the small tiles say at a glance: when the queue is done and what it waits for, the last
//! seven days, and the upload over the time the big chart shows.

use chrono::{Datelike as _, Days, NaiveDate};
use gpui_kit::{
    Bounds, Canvas, Div, Hsla, InteractiveElement as _, ParentElement as _, Pixels, SharedString,
    StatefulInteractiveElement as _, Styled as _, canvas, div, px,
};

use crate::theme::Words as _;
use crate::{
    api::{DayTotal, StateName, Torrent},
    format::{bytes, day, weekday_short},
    i18n::{L, Lf, plural},
    theme::{Palette},
    views::dialogs::tip,
};

use super::meters::Snap;

// ---- the queue ----------------------------------------------------------------------------------

/// The downloads as one: how many run and wait, how much of them is here and when they are done.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Queue {
    pub running: usize,
    pub waiting: usize,
    pub paused: usize,
    /// Something was downloaded before.
    pub done: bool,
    /// Bytes of those that run and wait: here already, and all of them.
    pub have: u64,
    pub want: u64,
    /// Seconds left at the speeds of now (`present::all_done_in`).
    pub eta: Option<u64>,
}

impl Queue {
    pub fn of<'a>(list: impl IntoIterator<Item = &'a Torrent, IntoIter: Clone>) -> Self {
        let list = list.into_iter();
        let mut q = Queue { eta: crate::present::all_done_in(list.clone()), ..Queue::default() };
        for t in list {
            if t.finished {
                q.done = true;
                continue;
            }
            match t.state {
                StateName::Downloading => q.running += 1,
                StateName::Queued => q.waiting += 1,
                StateName::Paused => {
                    q.paused += 1;
                    continue;
                }
                _ => continue,
            }
            q.want += t.selected_bytes;
            q.have += t.progress_bytes.min(t.selected_bytes);
        }
        q
    }

    /// The line under the title, the longest first: what runs and what waits, or how many run at
    /// once while none does.
    pub fn captions(&self, at_once: u32) -> [String; 2] {
        let runs = || Lf!(
            "{running} downloading",
            "{ru_word} {running}",
            running = self.running,
            ru_word = plural(self.running as u64, ["", ""], ["качается", "качаются", "качаются"]),
        );
        let waits = || Lf!(
            "{waiting} waiting",
            "{ru_word} {waiting}",
            waiting = self.waiting,
            ru_word = plural(self.waiting as u64, ["", ""], ["ждёт", "ждут", "ждут"]),
        );
        match (self.running, self.waiting) {
            (0, 0) => {
                let text = Lf!("up to {at_once} at once", "до {at_once} сразу");
                [text.clone(), text]
            }
            (_, 0) => [runs(), runs()],
            (0, _) => [waits(), waits()],
            _ => [format!("{} · {}", runs(), waits()), runs()],
        }
    }

    /// The figure and its unit, the longer one first; None where there is no time to tell.
    pub fn left(&self) -> Option<(String, [&'static str; 2])> {
        let s = self.eta?;
        Some(if s < 3600 {
            let min = [L("min left", "мин осталось"), L("min", "мин")];
            (s.div_ceil(60).max(1).to_string(), min)
        } else if s < 48 * 3600 {
            let hours = [L("h left", "ч осталось"), L("h", "ч")];
            (format!("{}:{:02}", s / 3600, (s % 3600) / 60), hours)
        } else {
            let days = [L("days left", "дн осталось"), L("days", "дн")];
            ((s / 86_400).to_string(), days)
        })
    }

    /// What stands in the figure's place then.
    pub fn word(&self) -> String {
        if self.running > 0 {
            L("No peers yet", "Ждём пиров").to_owned()
        } else if self.waiting > 0 {
            L("Waiting", "В очереди").to_owned()
        } else if self.paused > 0 {
            Lf!("{paused} paused", "На паузе {paused}", paused = self.paused)
        } else if self.done {
            L("All done", "Всё скачано").to_owned()
        } else {
            L("Empty", "Пусто").to_owned()
        }
    }

    /// The share of the whole queue that is here, and its hint; None while nothing is to come.
    pub fn progress(&self) -> Option<(f32, String)> {
        (self.want > 0).then(|| {
            let (have, want) = (bytes(self.have), bytes(self.want));
            let hint = Lf!("The whole queue: {have} of {want}", "Вся очередь: {have} из {want}");
            ((self.have as f64 / self.want as f64) as f32, hint)
        })
    }
}

// ---- seven days ---------------------------------------------------------------------------------

/// The last seven days, today last: what came (or, `up`, what Air gave).
pub fn week(daily: &[DayTotal], today: NaiveDate, up: bool) -> Vec<(NaiveDate, u64)> {
    (0..7u64)
        .rev()
        .filter_map(|back| today.checked_sub_days(Days::new(back)))
        .map(|date| {
            let key = date.format("%Y-%m-%d").to_string();
            let of = daily.iter().find(|d| d.date == key);
            (date, of.map_or(0, |d| if up { d.air_up() } else { d.down }))
        })
        .collect()
}

/// «вт», "Tu": two letters, the same in every size of the text. In Chinese the last sign tells the
/// day («周四»), and one is as wide as two letters.
fn letters(date: NaiveDate) -> String {
    let day = weekday_short(date.weekday().num_days_from_sunday() as usize);
    match day.chars().next_back().filter(|c| *c >= '\u{2e80}') {
        Some(sign) => sign.to_string(),
        None => day.chars().take(2).collect(),
    }
}

/// The days as columns with their names under them; each tells its date and what it was. As high
/// as the box it is given.
pub fn week_columns(days: &[(NaiveDate, u64)], ghost: Hsla, p: &Palette) -> Div {
    let top = days.iter().map(|d| d.1).max().unwrap_or(0).max(1) as f32;
    let last = days.len().saturating_sub(1);
    let more = L("Click for the statistics", "Щёлкните, чтобы открыть статистику");
    // The names of the first and the last day end where the tile's other lines do.
    div().h_full().mx(px(-4.)).flex().children(days.iter().enumerate().map(|(i, &(date, v))| {
        let today = i == last;
        let ink = if today { p.text } else { p.text.opacity(0.62) };
        div()
            .id(SharedString::from(format!("hero-day-{i}")))
            .debug_selector(move || format!("hero-day-{i}"))
            .rest()
            .h_full()
            .col()
            .items_center()
            .gap(px(3.))
            .tooltip(tip(format!("{} · {}\n{more}", day(date), bytes(v))))
            .child(column(v as f32 / top, ink, ghost).w(px(10.)).flex_1().min_h_0())
            .child(
                div()
                    .text(10., 12.)
                    .whitespace_nowrap()
                    .text_color(if today { p.text } else { p.text_3 })
                    .child(letters(date)),
            )
    }))
}

/// One column standing on the bottom, `share` 0..1 of the box, a faint one of its full height
/// behind it; anything above zero is at least two pixels high.
fn column(share: f32, ink: Hsla, ghost: Hsla) -> Canvas<()> {
    canvas(
        |_, _, _| {},
        move |b: Bounds<Pixels>, (), window, _| {
            let snap = Snap::new(window);
            let (x0, x1) = (b.left().as_f32(), b.right().as_f32());
            let (top, bottom) = (b.top().as_f32(), b.bottom().as_f32());
            let r = [2., 2., 0., 0.];
            snap.rect(window, [x0, top, x1, bottom], r, ghost);
            if share > 0. {
                let tall = (share.min(1.) * (bottom - top)).max(2.);
                snap.rect(window, [x0, bottom - tall, x1, bottom], r, ink);
            }
        },
    )
}

// ---- the upload beside the big chart --------------------------------------------------------------

/// `cols` side by side over the whole box, as the big chart draws its own: None where BoltTorrent
/// was not running, `peak` the value of a full column.
pub fn flow(cols: Vec<Option<f64>>, peak: f64, on: Hsla, off: Hsla) -> Canvas<()> {
    let quiet = !cols.iter().flatten().any(|v| *v > 0.);
    canvas(
        |_, _, _| {},
        move |b: Bounds<Pixels>, (), window, _| {
            let snap = Snap::new(window);
            let n = cols.len().max(1) as f32;
            let (left, w) = (b.left().as_f32(), b.size.width.as_f32());
            let (top, bottom) = (b.top().as_f32(), b.bottom().as_f32());
            let last = cols.len().saturating_sub(1);
            let r = [1.5, 1.5, 0., 0.];
            for (i, v) in cols.iter().enumerate() {
                let x0 = snap.edge(left + i as f32 * w / n);
                let x1 = snap.edge(left + (i + 1) as f32 * w / n) - 2. * snap.one();
                let Some(v) = v.filter(|_| !quiet) else {
                    let floor = Hsla { a: (off.a * 2.).min(1.), ..off };
                    snap.rect(window, [x0, bottom - 2., x1, bottom], [0.; 4], floor);
                    continue;
                };
                snap.rect(window, [x0, top, x1, bottom], r, off);
                if v > 0. {
                    let tall = ((v / peak) as f32 * (bottom - top)).clamp(2., bottom - top);
                    let ink = if i == last { on } else { on.opacity(on.a * 0.86) };
                    snap.rect(window, [x0, bottom - tall, x1, bottom], r, ink);
                }
            }
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::Kind,
        i18n::{Lang, TEST_LOCK, set_lang},
        views::list::sort::tests::torrent,
    };

    fn of(state: StateName, have: u64, down: u64) -> Torrent {
        let mut t = torrent("t", Kind::Intake, state);
        (t.selected_bytes, t.progress_bytes, t.down_bps) = (1000, have, down);
        t
    }

    #[test]
    fn the_queue_says_when_it_is_done_and_what_it_waits_for() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        use StateName::*;
        let q = Queue::of(&[of(Downloading, 400, 2), of(Queued, 0, 0), of(Paused, 0, 0)]);
        assert_eq!((q.have, q.want, q.eta), (400, 2000, Some(800)), "a paused one is not waited for");
        assert_eq!(q.captions(3), ["качается 1 · ждёт 1", "качается 1"]);
        assert_eq!(q.left().unwrap(), ("14".into(), ["мин осталось", "мин"]));
        assert_eq!(q.progress().unwrap().0, 0.2);
        let mut lone = of(Downloading, 500, 1);
        lone.eta_secs = Some(5600);
        let q2 = Queue::of(&[of(Downloading, 400, 9), lone]);
        assert_eq!(q2.left().unwrap().0, "1:33", "no sooner than the slowest row says of itself");
        let slow = Queue { eta: Some(26 * 3600 + 300), ..q };
        assert_eq!(slow.left().unwrap().0, "26:05");
        let slower = Queue { eta: Some(9 * 86_400), ..q };
        assert_eq!(slower.left().unwrap(), ("9".into(), ["дн осталось", "дн"]));

        let word = |list: &[Torrent]| Queue::of(list).word();
        assert_eq!(word(&[of(Downloading, 400, 0)]), "Ждём пиров");
        assert_eq!(word(&[of(Paused, 0, 0), of(Paused, 5, 0)]), "На паузе 2");
        let mut done = of(Seeding, 1000, 0);
        done.finished = true;
        assert_eq!(word(std::slice::from_ref(&done)), "Всё скачано");
        assert_eq!(word(&[]), "Пусто");
        let idle = Queue::of(&[done]);
        assert_eq!((idle.captions(3)[0].as_str(), idle.progress()), ("до 3 сразу", None));
        set_lang(Lang::En);
        assert_eq!(q.captions(3)[0], "1 downloading · 1 waiting");
    }

    #[test]
    fn a_week_ends_today_and_keeps_its_empty_days() {
        let today = NaiveDate::from_ymd_opt(2026, 12, 22).unwrap();
        let of = |date: &str, down| DayTotal { date: date.into(), down, ..Default::default() };
        let week = week(&[of("2026-12-15", 9), of("2026-12-16", 5), of("2026-12-22", 7)], today, false);
        assert_eq!(week.iter().map(|d| d.1).collect::<Vec<_>>(), [5, 0, 0, 0, 0, 0, 7]);
        assert_eq!(week[6].0, today);
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        assert_eq!(letters(today), "вт");
        set_lang(Lang::En);
        assert_eq!(letters(today), "Tu");
    }
}
