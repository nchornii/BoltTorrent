//! The panel's chart: what a download received while it is one, and what the torrent gave away
//! after that, by the minute (the half hour), the hour (the day), the quarter of a day (the week)
//! or the day (the month). The engine counts both whether anybody looks or not, so the time
//! before the click is there too. Until somebody chooses, it opens on the shortest span that has
//! something in it; a span with nothing says so in a line and draws no empty box.

use chrono::Timelike as _;
use gpui_kit::{
    AnyElement, Context, FontWeight, Hsla, InteractiveElement as _, IntoElement, ParentElement as _,
    SharedString, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::{
    api::{ChartSpan, Kind, Torrent, UploadDays},
    format::{bytes, local, speed},
    i18n::{L, Lf},
    theme::{self, KeyStop as _, Words as _, Palette},
    views::tablo::meters,
};

use super::{
    DetailsView,
    long_chart::{bar_start, long_bars, long_caption, long_label},
    panel::{sec, text_scale},
    ui, unix_now,
};

/// The height of the bars, and in a window of little height.
const BARS_H: f32 = 84.;
const LOW_H: f32 = 56.;
const LOW_WINDOW: f32 = 720.;

/// What is known of a torrent's traffic one way.
#[derive(Clone, Copy, Default)]
struct Past<'a> {
    receiving: bool,
    now: u64,
    added: u64,
    minutes: &'a [u64],
    hours: &'a [u64],
    /// None: not loaded.
    days: Option<&'a UploadDays>,
    /// More came than is counted (`Received::at_least`).
    at_least: bool,
}

/// The chart of a span, ready to draw.
struct Bars {
    vals: Vec<u64>,
    /// What each bar's tooltip says.
    tips: Vec<String>,
    axis: [String; 3],
    caption: String,
}

fn long(span: ChartSpan) -> bool {
    matches!(span, ChartSpan::Week | ChartSpan::Month)
}

impl Past<'_> {
    /// Its values over `span`; None: not loaded yet.
    fn values(&self, span: ChartSpan) -> Option<Vec<u64>> {
        match span {
            ChartSpan::Week | ChartSpan::Month => self.days.map(|d| long_bars(d, span)),
            ChartSpan::Day => Some(self.hours.to_vec()).filter(|v| !v.is_empty()),
            _ => {
                let mut v = Some(self.minutes.to_vec()).filter(|v| !v.is_empty())?;
                // The minutes before it was added belong to an earlier life of the same torrent
                // (removed and added again), not to this one.
                let n = v.len();
                for (i, x) in v.iter_mut().enumerate() {
                    if self.now.saturating_sub(((n - 1 - i) * 60) as u64) < self.added {
                        *x = 0;
                    }
                }
                Some(v)
            }
        }
    }

    fn has(&self, span: ChartSpan) -> bool {
        self.values(span).is_some_and(|v| v.iter().any(|x| *x > 0))
    }

    /// The shortest span with something in it, of those that are loaded.
    fn opens_on(&self) -> ChartSpan {
        [ChartSpan::HalfHour, ChartSpan::Day, ChartSpan::Week, ChartSpan::Month]
            .into_iter()
            .find(|s| self.has(*s))
            .unwrap_or(ChartSpan::HalfHour)
    }

    /// Nothing moved in it.
    fn quiet(&self, span: ChartSpan) -> &'static str {
        match (self.receiving, span) {
            (true, ChartSpan::Day) => L("Nothing received in the last day", "За сутки ничего не скачано"),
            (true, ChartSpan::Week) => {
                L("Nothing received in the last week", "За неделю ничего не скачано")
            }
            (true, ChartSpan::Month) => {
                L("Nothing received in the last month", "За месяц ничего не скачано")
            }
            (true, _) => L("Nothing received in the last half hour", "За полчаса ничего не скачано"),
            (false, ChartSpan::Day) => {
                L("Nothing sent in the last day", "За сутки ничего не отдано")
            }
            (false, ChartSpan::Week) => {
                L("Nothing sent in the last week", "За неделю ничего не отдано")
            }
            (false, ChartSpan::Month) => {
                L("Nothing sent in the last month", "За месяц ничего не отдано")
            }
            (false, _) => {
                L("Nothing sent in the last half hour", "За полчаса ничего не отдано")
            }
        }
    }

    fn bars(&self, span: ChartSpan) -> Option<Bars> {
        let vals = self.values(span)?;
        let n = vals.len();
        // The quarter of a day, or the day, a bar of the long charts is (local, since 1970).
        let last_bar = self.days.map_or(0, |d| if span == ChartSpan::Week { d.end } else { d.end / 4 });
        // The engine counts whole hours of the clock (unix time) and minutes back from the last
        // second it saw: the labels say exactly those spans, in local time.
        let hour = |i: usize| {
            let start = (self.now / 3600).saturating_sub((n - 1 - i) as u64) * 3600;
            (local(start), local(start + 3600))
        };
        let label = |i: usize| -> String {
            if long(span) {
                long_label(last_bar.saturating_sub((n - 1 - i) as u64), span)
            } else if span == ChartSpan::Day {
                let (s, e) = hour(i);
                format!("{:02}:{:02}–{:02}:{:02}", s.hour(), s.minute(), e.hour(), e.minute())
            } else if i + 1 == n {
                L("the last minute", "последняя минута").to_owned()
            } else {
                let m = n - 1 - i;
                Lf!("{m}–{m2} min ago", "{m}–{m2} мин назад", m2 = m + 1)
            }
        };
        let by_minute = !long(span) && span != ChartSpan::Day;
        let tips = vals
            .iter()
            .enumerate()
            .map(|(i, &v)| {
                let what = match v {
                    0 => L("quiet", "тихо").to_owned(),
                    // How fast it came is what a download's minutes are looked at for.
                    v if by_minute && self.receiving && i + 1 < n => speed(v / 60),
                    v => bytes(v),
                };
                format!("{}{colon}{what}", label(i), colon = crate::i18n::colon())
            })
            .collect();
        let axis = if long(span) {
            let date = |i: usize| {
                let d = bar_start(last_bar.saturating_sub((n - 1 - i) as u64), span).date();
                crate::format::day_month_whole(d)
            };
            [date(0), date(n / 2), L("today", "сегодня").to_owned()]
        } else if span == ChartSpan::Day {
            let at = |i: usize| {
                let s = hour(i).0;
                format!("{:02}:{:02}", s.hour(), s.minute())
            };
            [at(0), at(n / 2), L("now", "сейчас").to_owned()]
        } else {
            [
                Lf!("{n} min ago", "{n} мин назад"),
                (n - n / 2).to_string(),
                L("now", "сейчас").to_owned(),
            ]
        };
        let total: u64 = vals.iter().sum();
        let most = (0..n).max_by_key(|&i| vals[i]).filter(|&i| vals[i] > 0);
        let sum = if self.at_least {
            Lf!("at least {size}", "не меньше {size}", size = bytes(total))
        } else {
            bytes(total)
        };
        let caption = if total == 0 {
            self.quiet(span).to_owned()
        } else if let Some(d) = self.days.filter(|_| long(span)) {
            long_caption(d, span, self.added, self.now, &sum, most.map(label))
        } else if span == ChartSpan::Day {
            let at = most.map(|i| label(i).split('–').next().unwrap_or("").to_owned());
            let at = at.unwrap_or_default();
            Lf!("{sum} in the last day, most at {at}", "За сутки {sum}, больше всего в {at}")
        } else if self.receiving {
            let of = n - vals.iter().position(|v| *v > 0).unwrap_or(0);
            if of < 2 {
                Lf!("{sum} in the last minute", "За последнюю минуту {sum}")
            } else {
                let mean = speed(total / (of as u64 * 60));
                Lf!("{sum} in {of} min, {mean} on average", "За {of} мин {sum}, в среднем {mean}")
            }
        } else {
            // The bar drawn brighter is the busiest minute: the caption says which it is.
            let at = most.map(label).unwrap_or_default();
            Lf!("{sum} in the last 30 minutes, most {at}", "За 30 минут {sum}, больше всего {at}")
        };
        Some(Bars { vals, tips, axis, caption })
    }
}

/// The bars of `span` in `(all of them, the tallest)` with their axis and what they come to, or the
/// words for nothing.
fn chart_of(
    past: &Past,
    span: ChartSpan,
    (soft, bright): (Hsla, Hsla),
    tall: f32,
    p: &Palette,
) -> AnyElement {
    let Some(b) = past.bars(span) else {
        return ui::note(L("Loading…", "Загружаем…"), p).mt_0().into_any_element();
    };
    let caption = div()
        .debug_selector(|| "panel-chart-says".into())
        .text_size(theme::fs(12.))
        .text_color(p.text_2)
        .font_features(theme::tnum())
        .child(b.caption);
    let max = b.vals.iter().copied().max().unwrap_or(0);
    if max == 0 {
        return caption.into_any_element();
    }
    let peak = b.vals.iter().position(|v| *v == max);
    let gap = if b.vals.len() <= 28 { 3. } else { 2. };
    let mut bars = div().h(px(tall)).flex().items_end().gap(px(gap));
    for (i, (&v, tip)) in b.vals.iter().zip(b.tips).enumerate() {
        let h = if v == 0 {
            2.
        } else {
            ((v as f64 / max as f64).sqrt() * f64::from(tall - 2.)).max(3.) as f32
        };
        bars = bars.child(
            div()
                .id(SharedString::from(format!("panel-bar-{i}")))
                .debug_selector(move || format!("panel-bar-{i}"))
                .flex_1()
                .h(px(h))
                .rounded_t(px(if v == 0 { 1. } else { 2. }))
                .when(v == 0, |d| d.rounded(px(1.)))
                .bg(if v == 0 {
                    p.piece_miss
                } else if Some(i) == peak {
                    bright
                } else {
                    soft
                })
                .tooltip(ui::tip(tip)),
        );
    }
    div()
        .col()
        .gap(px(6.))
        .child(bars)
        .child(
            div()
                .flex()
                .justify_between()
                .text_size(theme::fs(10.5))
                .text_color(p.text_3)
                .font_features(theme::tnum())
                .children(b.axis.map(|s| div().child(s))),
        )
        .child(caption)
        .into_any_element()
}

impl DetailsView {
    fn past<'a>(&'a self, t: &'a Torrent) -> Past<'a> {
        let (now, added) = (unix_now(), t.added_unix);
        if t.kind == Kind::Intake && !t.finished {
            let past = Past { receiving: true, now, added, ..Past::default() };
            return self.received.as_ref().map_or(past, |r| Past {
                minutes: &r.minutes,
                hours: &r.hours,
                days: Some(&r.days),
                at_least: r.at_least,
                ..past
            });
        }
        Past {
            now,
            added,
            minutes: self.minutes.as_deref().unwrap_or_default(),
            hours: &t.up_hours,
            days: self.days.as_ref(),
            ..Past::default()
        }
    }

    /// Whether there is a chart to speak of. What a new download has not received yet, and what
    /// a stopped one never gave, take no place.
    pub(super) fn has_chart(&self, t: &Torrent, at_work: bool) -> bool {
        let past = self.past(t);
        if past.receiving { past.has(past.opens_on()) } else { at_work || t.uploaded_bytes > 0 }
    }

    pub(super) fn panel_chart(
        &self,
        t: &Torrent,
        p: &Palette,
        top: f32,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let past = self.past(t);
        let span = self.chart.unwrap_or_else(|| past.opens_on());
        let title = if past.receiving { L("Download", "Приём") } else { L("Upload", "Отдача") };
        // The four names need about 300 px with the title beside them: in a narrower column they
        // take a line of their own.
        let narrow = self.room.is_some_and(|w| w < 305. * text_scale());
        let switch = self.span_switch(span, narrow, p, cx);
        let sec = if narrow {
            sec(title, None, top, p).child(switch)
        } else {
            sec(title, Some(switch), top, p)
        };
        let low = crate::chrome::room(window).height.as_f32() < LOW_WINDOW;
        let ink = (meters::ink_soft(p), p.text);
        sec.child(chart_of(&past, span, ink, if low { LOW_H } else { BARS_H }, p)).into_any_element()
    }

    /// The spans of the chart for Classic's speed tab, and the chart under them.
    pub(super) fn traffic_spans(&self, t: &Torrent, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let span = self.chart.unwrap_or_else(|| self.past(t).opens_on());
        self.span_switch(span, false, p, cx)
    }

    /// `color`: of the way it goes.
    pub(super) fn traffic(&self, t: &Torrent, color: Hsla, tall: f32, p: &Palette) -> AnyElement {
        let past = self.past(t);
        let span = self.chart.unwrap_or_else(|| past.opens_on());
        chart_of(&past, span, (color.opacity(0.55), color), tall, p)
    }

    fn span_switch(
        &self,
        now: ChartSpan,
        narrow: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut seg = div().flex().p(px(2.)).gap(px(1.)).rounded(theme::r(8.)).bg(p.raise_2);
        for (id, label, to) in [
            ("panel-span-30", L("30 min", "30 мин"), ChartSpan::HalfHour),
            ("panel-span-day", L("Day", "Сутки"), ChartSpan::Day),
            ("panel-span-week", L("Week", "Неделя"), ChartSpan::Week),
            ("panel-span-month", L("Month", "Месяц"), ChartSpan::Month),
        ] {
            let (hover, raise) = (p.text, p.raise);
            seg = seg.child(
                div()
                    .id(id)
                    .debug_selector(move || id.to_owned())
                    .h(px(22.))
                    .px(px(if narrow { 2. } else { 8. }))
                    .when(narrow, |d| d.flex_1().justify_center())
                    .rounded(theme::r(6.))
                    .flex()
                    .items_center()
                    .text_size(theme::fs(11.5))
                    .font_weight(FontWeight::MEDIUM)
                    .whitespace_nowrap()
                    .cursor_pointer()
                    .key_stop()
                    .map(|d| {
                        if now == to {
                            d.bg(raise)
                                .text_color(p.text)
                                .shadow(vec![ui::small_shadow(0.08)])
                        } else {
                            d.text_color(p.text_2).hover(move |s| s.text_color(hover))
                        }
                    })
                    .child(label)
                    .on_click(cx.listener(move |this, _, _, cx| this.show_chart(to, cx))),
            );
        }
        seg.into_any_element()
    }

    /// Another span of the chart; a seed's long ones are asked of the engine at once.
    fn show_chart(&mut self, span: ChartSpan, cx: &mut Context<Self>) {
        self.chart = Some(span);
        if long(span) && self.days.is_none() {
            self.restart(cx);
        }
        cx.notify();
    }

    /// Whether the chart needs a seed's quarters of a day.
    pub(super) fn wants_days(&self) -> bool {
        self.chart.is_some_and(long)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, TEST_LOCK, set_lang};

    const MB: u64 = 1 << 20;

    fn past(minutes: &[u64]) -> Past<'_> {
        Past { receiving: true, now: 1_800_000_000, minutes, ..Past::default() }
    }

    /// «30 мин» is half an hour, however young the download is.
    #[test]
    fn a_young_download_has_the_half_hour_it_says() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        let mut m = [0u64; 30];
        m[26..].copy_from_slice(&[60 * MB, 120 * MB, 180 * MB, 30 * MB]);
        let b = past(&m).bars(ChartSpan::HalfHour).unwrap();
        assert_eq!(b.vals.len(), 30);
        assert_eq!(b.axis, ["30 мин назад", "15", "сейчас"]);
        assert_eq!(b.caption, "За 4 мин 390\u{a0}МБ, в среднем 1,6\u{a0}МБ/с");
        assert_eq!(b.tips[27], "2–3 мин назад: 2,0\u{a0}МБ/с");
        assert_eq!(b.tips[29], format!("последняя минута: {}", bytes(30 * MB)));
        // The first minute: no average of it yet.
        let mut one = [0u64; 30];
        one[29] = 5 * MB;
        let said = past(&one).bars(ChartSpan::HalfHour).unwrap().caption;
        assert_eq!(said, "За последнюю минуту 5,0\u{a0}МБ");
        set_lang(Lang::En);
    }

    #[test]
    fn it_opens_on_the_shortest_span_that_has_something() {
        let quiet = [0u64; 30];
        let mut hours = [0u64; 24];
        let none = Past { hours: &hours, ..past(&quiet) };
        assert_eq!(none.opens_on(), ChartSpan::HalfHour);
        assert!(!none.has(none.opens_on()));
        hours[3] = MB;
        let day = Past { hours: &hours, ..past(&quiet) };
        assert_eq!(day.opens_on(), ChartSpan::Day);
        let d = UploadDays { quarters: vec![MB; 120], end: 80_000, since_unix: Some(0) };
        let week = Past { days: Some(&d), ..past(&quiet) };
        assert_eq!(week.opens_on(), ChartSpan::Week);
    }

    #[test]
    fn what_is_not_known_whole_is_said_so() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let mut hours = [0u64; 24];
        hours[20] = 40 * MB;
        let p = Past { hours: &hours, at_least: true, ..past(&[]) };
        let said = p.bars(ChartSpan::Day).unwrap().caption;
        assert!(said.starts_with("at least 40.0\u{a0}MB in the last day"), "{said}");
        assert_eq!(p.quiet(ChartSpan::Week), "Nothing received in the last week");
        assert!(p.bars(ChartSpan::HalfHour).is_none(), "not loaded");
        // What went out before the torrent was added is not its own.
        let m = [MB; 30];
        let up = Past { receiving: false, added: 1_800_000_000 - 90, ..past(&m) };
        assert_eq!(up.bars(ChartSpan::HalfHour).unwrap().vals.iter().sum::<u64>(), 2 * MB);
    }
}
