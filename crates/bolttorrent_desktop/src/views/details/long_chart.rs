//! The panel's chart over a week and a month: the bars of a torrent's quarters of a day
//! (`UploadDays`), when each begins, and what they come to.

use chrono::{Datelike as _, Timelike as _};

use crate::{
    api::{ChartSpan, UploadDays},
    format::local,
    i18n::{L, Lf},
};

/// The bars of the long charts: 28 quarters of a day, or 30 days.
pub(super) fn long_bars(d: &UploadDays, span: ChartSpan) -> Vec<u64> {
    if span == ChartSpan::Week {
        return d.quarters[d.quarters.len().saturating_sub(28)..].to_vec();
    }
    let mut out = vec![0u64; 30];
    for (age, bytes) in d.quarters.iter().rev().enumerate() {
        // Whole local days back from today's.
        let day = (d.end / 4).saturating_sub(d.end.saturating_sub(age as u64) / 4) as usize;
        if let Some(slot) = 29usize.checked_sub(day).map(|i| &mut out[i]) {
            *slot = slot.saturating_add(*bytes);
        }
    }
    out
}

/// When a bar of the long charts begins, in local time.
pub(super) fn bar_start(bar: u64, span: ChartSpan) -> chrono::NaiveDateTime {
    let secs = bar * if span == ChartSpan::Week { 6 * 3600 } else { 86_400 };
    chrono::DateTime::from_timestamp(i64::try_from(secs).unwrap_or(0), 0)
        .unwrap_or_default()
        .naive_utc()
}

/// "Thu 18:00–24:00" in the week, "Tue, 3 Dec" in the month.
pub(super) fn long_label(bar: u64, span: ChartSpan) -> String {
    let at = bar_start(bar, span);
    if span == ChartSpan::Month {
        return crate::format::day(at.date());
    }
    let wd = crate::format::weekday_short(at.weekday().num_days_from_sunday() as usize);
    format!("{wd} {:02}:00–{:02}:00", at.hour(), at.hour() + 6)
}

/// What the bars of a long chart come to (`total`, in words), and where the most went. The days before the engine
/// counted them (or before the torrent was there) are not passed off as quiet.
pub(super) fn long_caption(
    d: &UploadDays,
    span: ChartSpan,
    added: u64,
    now: u64,
    total: &str,
    most: Option<String>,
) -> String {
    let secs = if span == ChartSpan::Week { 7 } else { 30 } * 86_400;
    let since = d.since_unix.unwrap_or(now).max(added);
    let whole = since + secs <= now + 86_400;
    let over = if whole {
        match span {
            ChartSpan::Week => L("in the last week", "за неделю").to_owned(),
            _ => L("in the last month", "за месяц").to_owned(),
        }
    } else {
        let day = crate::format::day_month_whole(local(since).date_naive());
        Lf!("since {day}", "с\u{a0}{day}")
    };
    let most = most.map(|at| Lf!(", most on {at}", ", больше всего — {at}"));
    let said = Lf!("{total} {over}", "{over} {total}");
    let mut first = said.chars();
    let said = match first.next() {
        Some(c) => c.to_uppercase().chain(first).collect::<String>(),
        None => said,
    };
    format!("{said}{}", most.unwrap_or_default())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, TEST_LOCK, set_lang};

    /// 18 Dec 2026 is day 20805 since 1970, a Friday.
    const FRIDAY: u64 = 20_805;

    #[test]
    fn a_month_is_thirty_whole_days_and_a_week_its_quarters() {
        // Friday noon: the third quarter of the day.
        let d = UploadDays {
            quarters: (1..=120).collect(),
            end: FRIDAY * 4 + 2,
            since_unix: Some(0),
        };
        let month = long_bars(&d, ChartSpan::Month);
        assert_eq!(month.len(), 30);
        assert_eq!(month[29], 118 + 119 + 120, "today so far");
        assert_eq!(month[28], 114 + 115 + 116 + 117);
        assert_eq!(month[0], 2 + 3 + 4 + 5, "a whole day too");
        let week = long_bars(&d, ChartSpan::Week);
        assert_eq!((week.len(), week[0], week[27]), (28, 93, 120));

        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        assert_eq!(long_label(d.end, ChartSpan::Week), "пт 12:00–18:00");
        assert_eq!(long_label(d.end - 3, ChartSpan::Week), "чт 18:00–24:00");
        assert_eq!(long_label(FRIDAY, ChartSpan::Month), "пт, 18 дек");
        set_lang(Lang::En);
    }

    #[test]
    fn days_nobody_counted_are_not_called_quiet() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        let now = FRIDAY * 86_400;
        let said = |since, added, total, span| {
            let d = UploadDays { quarters: vec![], end: 0, since_unix: Some(since) };
            long_caption(&d, span, added, now, &crate::format::bytes(total), Some("пт".into()))
        };
        let week = ChartSpan::Week;
        assert_eq!(said(0, 0, 1 << 30, week), "За неделю 1,0\u{a0}ГБ, больше всего — пт");
        assert!(said(0, 0, 1 << 30, ChartSpan::Month).starts_with("За месяц 1,0"));
        // Counted for three days, or added three days ago.
        for (since, added) in [(now - 3 * 86_400, 0), (0, now - 3 * 86_400)] {
            let text = said(since, added, 1 << 30, week);
            assert!(text.starts_with("С\u{a0}1") && text.contains("дек 1,0"), "{text}");
        }
        set_lang(Lang::En);
    }
}
