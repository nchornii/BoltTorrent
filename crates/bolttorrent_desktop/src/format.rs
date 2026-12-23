//! Numbers, sizes, speeds and times in the reader's language (ui/src/app/format.ts). Sizes use
//! binary units, like Windows Explorer. Times are local.

use chrono::{DateTime, Datelike as _, Local, NaiveDate, TimeZone as _, Timelike as _};

pub use bolttorrent_lang::numbers::{decimal, grouped, percent_sign};

pub use crate::i18n::count;
use crate::i18n::{L, Lc, Lf};

/// A no-break space: a number keeps its unit on its line ("4,4 ГБ" never splits in two).
pub const NB: char = '\u{a0}';

/// The units of a size, the smallest first.
pub fn units() -> [&'static str; 6] {
    [L("B", "Б"), L("KB", "КБ"), L("MB", "МБ"), L("GB", "ГБ"), L("TB", "ТБ"), L("PB", "ПБ")]
}

/// Which "May" it is.
pub const SHORT_MONTH: &str = "the short name of a month";

fn months() -> [&'static str; 12] {
    [
        Lc(SHORT_MONTH, "Jan", "янв"), Lc(SHORT_MONTH, "Feb", "фев"), Lc(SHORT_MONTH, "Mar", "мар"), Lc(SHORT_MONTH, "Apr", "апр"), Lc(SHORT_MONTH, "May", "мая"), Lc(SHORT_MONTH, "Jun", "июн"),
        Lc(SHORT_MONTH, "Jul", "июл"), Lc(SHORT_MONTH, "Aug", "авг"), Lc(SHORT_MONTH, "Sep", "сен"), Lc(SHORT_MONTH, "Oct", "окт"), Lc(SHORT_MONTH, "Nov", "ноя"), Lc(SHORT_MONTH, "Dec", "дек"),
    ]
}

/// From Sunday.
fn weekdays() -> [&'static str; 7] {
    [
        L("Sun", "вс"), L("Mon", "пн"), L("Tue", "вт"), L("Wed", "ср"), L("Thu", "чт"), L("Fri", "пт"),
        L("Sat", "сб"),
    ]
}

/// The words of this file, which stand between figures: the layout check knows them for the window's.
#[cfg(test)]
pub fn words() -> Vec<&'static str> {
    let short = [per_second(), L("at", "в")];
    [&units()[..], &short, &spans(), &months(), &weekdays()].concat()
}

/// "3 Dec" / "3 дек".
pub fn day_month(d: NaiveDate) -> String {
    // translators: A day with the short name of its month. A language may turn them round.
    Lf!("{day} {month}", "{day} {month}", day = d.day(), month = month_short(d))
}

/// "3 Dec 2025" / "3 дек 2025".
pub fn day_month_year(d: NaiveDate) -> String {
    // translators: A date in short. A language may put its parts in another order.
    Lf!("{day} {month} {year}", "{day} {month} {year}", day = d.day(), month = month_short(d), year = d.year())
}

/// How much wider "28 Sep" has to be in the language of a translation («szept. 28.»), where a
/// column or a step of a chart was measured for the two languages of the code. Never narrower.
pub fn day_wide() -> f32 {
    if !matches!(crate::i18n::lang(), crate::i18n::Lang::Other(_)) {
        return 1.;
    }
    let of = |m| NaiveDate::from_ymd_opt(2026, m, 28).map_or(0, |d| day_month(d).chars().count());
    ((1..=12).map(of).max().unwrap_or(0) as f32 / 6.).max(1.)
}

/// "3 Dec" that stays on one line.
pub fn day_month_whole(d: NaiveDate) -> String {
    day_month(d).replace(' ', "\u{a0}")
}

/// "Tue, 3 Dec 2025" / "вт, 3 дек 2025".
pub fn day_year(d: NaiveDate) -> String {
    // translators: A day with its weekday and the year: "Tue, 3 Dec 2025"; {day} is "Tue, 3 Dec".
    Lf!("{day} {year}", "{day} {year}", day = day(d), year = d.year())
}

/// "Nov 2026", of a month's name as it is to be written, short or whole.
pub fn month_year(month: &str, d: NaiveDate) -> String {
    // translators: A month and its year: "November 2026", also with a short name: "Nov 2026".
    Lf!("{month} {year}", "{month} {year}", year = d.year())
}

/// "16–22 Nov", "30 Nov – 6 Dec", "1 Dec 2025 – 1 Dec 2026"; one day alone is just its date.
pub fn days(from: NaiveDate, to: NaiveDate) -> String {
    if from == to {
        day_month(from)
    } else if from.year() != to.year() {
        format!("{} – {}", day_month_year(from), day_month_year(to))
    } else if from.month() == to.month() {
        // translators: Days of one month: "16–22 Nov".
        Lf!("{from}–{to} {month}", "{from}–{to} {month}", from = from.day(), to = to.day(), month = month_short(from))
    } else {
        format!("{} – {}", day_month(from), day_month(to))
    }
}

/// The same with the year they end in: "3–9 Dec 2026", "10 Nov – 9 Dec 2026".
pub fn days_year(from: NaiveDate, to: NaiveDate) -> String {
    if from == to {
        day_month_year(to)
    } else if from.year() != to.year() {
        days(from, to)
    } else {
        // translators: Several days and their year: "3–9 Dec 2026", "10 Nov – 9 Dec 2026"; {days} is all but the year.
        Lf!("{days} {year}", "{days} {year}", days = days(from, to), year = to.year())
    }
}

/// `Number.prototype.toFixed`: an exact tie rounds up there, to even in Rust's formatter.
fn to_fixed(v: f64, digits: usize) -> String {
    const MORE: usize = 25;
    let exact = format!("{:.*}", digits + MORE, v);
    let tail = &exact[exact.len() - MORE..];
    if v.is_finite() && tail.starts_with('5') && tail[1..].bytes().all(|b| b == b'0') {
        let step = 10f64.powi(-(digits as i32));
        return format!("{:.*}", digits, v + step / 2.0);
    }
    format!("{:.*}", digits, v)
}

/// A decimal number with the reader's decimal mark.
fn num(v: f64, digits: usize) -> String {
    decimal(to_fixed(v, digits))
}

/// "4.2 GB" / "4,2 ГБ".
pub fn bytes(n: u64) -> String {
    let units = units();
    if n == 0 {
        return format!("0{NB}{}", units[0]);
    }
    let mut i = 0;
    let mut v = n as f64;
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if i == 0 {
        return format!("{}{NB}{}", v.round(), units[0]);
    }
    // 999.6 MB would print as "1000 MB": move up a unit instead.
    if v >= 999.5 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    format!("{}{NB}{}", num(v, if v < 100.0 { 1 } else { 0 }), units[i])
}

pub fn per_second() -> &'static str {
    L("/s", "/с")
}

/// Splits "4.2 MB/s" into the number and the unit, for big displays.
pub fn speed_parts(bps: u64) -> (String, String) {
    let s = bytes(bps);
    match s.rsplit_once(NB) {
        Some((n, unit)) => (n.to_owned(), format!("{unit}{}", per_second())),
        None => (s, per_second().to_owned()),
    }
}

/// "4.2 MB/s"; "—" when nothing moves.
pub fn speed(bps: u64) -> String {
    if bps > 0 {
        format!("{}{}", bytes(bps), per_second())
    } else {
        "—".to_owned()
    }
}

/// "1.4×", "12×", "0.05×".
pub fn ratio(r: f64) -> String {
    if !r.is_finite() {
        return "—".to_owned();
    }
    if r > 0.0 && r < 0.095 {
        return format!("{}×", num(r, 2));
    }
    let digits = if r < 10.0 { 1 } else { 0 };
    // 0.97 and 49.8 would read «1.0×» and «50×», a copy milestone not reached yet: such a one
    // gets a digit more, cut instead of rounded.
    let step = 10f64.powi(digits);
    let near = (r * step).round() / step;
    if near > r && bolttorrent_core::copy_milestones().any(|m| f64::from(m) == near) {
        let step = step * 10.0;
        return format!("{}×", num((r * step).floor() / step, digits as usize + 1));
    }
    if r >= 9999.5 {
        return format!("{}×", crate::views::classic::grouped(r.round() as u64));
    }
    format!("{}×", num(r, digits as usize))
}

/// "65%" / "65 %": English writes the sign close, Russian puts a no-break space before it.
pub fn percent(f: f64) -> String {
    let p = f.clamp(0.0, 1.0) * 100.0;
    let sign = percent_sign();
    if p > 0.0 && p < 1.0 {
        return format!("<1{sign}");
    }
    if p > 99.0 && p < 100.0 {
        return format!("99{sign}");
    }
    // The engine's fractions are f32: 0.42 arrives as 0.41999998 and must not read "41%".
    format!("{}{sign}", (p + 1e-4).floor())
}

/// A second, a minute, an hour and a day, in short.
fn spans() -> [&'static str; 4] {
    [L("s", "с"), L("min", "мин"), L("h", "ч"), L("d", "дн")]
}

/// "6 min", "1 h 20 min", "2 d 3 h".
pub fn duration(secs: u64) -> String {
    let [s_, m_, h_, d_] = spans();
    let s = secs;
    if s < 60 {
        return format!("{s}{NB}{s_}");
    }
    let m = s / 60;
    if m < 60 {
        return format!("{m}{NB}{m_}");
    }
    let h = m / 60;
    if h < 24 {
        return match m % 60 {
            0 => format!("{h}{NB}{h_}"),
            rest => format!("{h}{NB}{h_} {rest}{NB}{m_}"),
        };
    }
    let d = h / 24;
    match h % 24 {
        0 => format!("{d}{NB}{d_}"),
        rest => format!("{d}{NB}{d_} {rest}{NB}{h_}"),
    }
}

/// "Display seconds in ETA" (qBittorrent 5.4), from the app settings.
static ETA_SECONDS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn set_eta_seconds(on: bool) {
    ETA_SECONDS.store(on, std::sync::atomic::Ordering::Relaxed);
}

/// A time left: like `duration`, or with its seconds when the setting asks ("1 min 20 s").
pub fn eta(secs: u64) -> String {
    if ETA_SECONDS.load(std::sync::atomic::Ordering::Relaxed) {
        eta_with_seconds(secs)
    } else {
        duration(secs)
    }
}

fn eta_with_seconds(secs: u64) -> String {
    let [s_, m_, h_, _] = spans();
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    if secs < 60 {
        format!("{s}{NB}{s_}")
    } else if h == 0 {
        format!("{m}{NB}{m_} {s}{NB}{s_}")
    } else if h < 24 {
        format!("{h}{NB}{h_} {m}{NB}{m_} {s}{NB}{s_}")
    } else {
        // Days away, seconds say nothing.
        duration(secs)
    }
}

/// A unix time as the local date and time.
pub fn local(unix: u64) -> DateTime<Local> {
    Local
        .timestamp_opt(unix as i64, 0)
        .single()
        .unwrap_or_else(crate::clock::local)
}

/// "14:02", or "14:02:37" with seconds.
pub fn clock(unix: u64, seconds: bool) -> String {
    let d = local(unix);
    if seconds {
        format!("{:02}:{:02}:{:02}", d.hour(), d.minute(), d.second())
    } else {
        format!("{:02}:{:02}", d.hour(), d.minute())
    }
}

/// "Tue, 3 Dec" / "вт, 3 дек".
pub fn day(date: NaiveDate) -> String {
    // translators: A day of this year in short, such as "Tue, 3 Dec".
    Lf!(
        "{weekday}, {day}",
        "{weekday}, {day}",
        weekday = weekdays()[date.weekday().num_days_from_sunday() as usize],
        day = day_month(date),
    )
}

pub fn month_short(date: NaiveDate) -> &'static str {
    months()[date.month0() as usize]
}

/// The short name of a weekday, 0 = Sunday.
pub fn weekday_short(i: usize) -> &'static str {
    weekdays()[i % 7]
}

fn days_between(unix: u64, now: u64) -> i64 {
    (local(now).date_naive() - local(unix).date_naive()).num_days()
}

/// "just now", "5 min ago", "yesterday at 14:02", "3 Dec".
pub fn ago(unix: u64, now: u64) -> String {
    let s = now as i64 - unix as i64;
    if s < 45 {
        return L("just now", "только что").to_owned();
    }
    if s < 3600 {
        let m = (s as f64 / 60.0).round();
        return Lf!("{m} min ago", "{m} мин назад");
    }
    let d = local(unix);
    let at = clock(unix, false);
    match days_between(unix, now) {
        0 => Lf!("today at {at}", "сегодня в {at}"),
        1 => Lf!("yesterday at {at}", "вчера в {at}"),
        2..=6 => {
            let wd = d.weekday().num_days_from_sunday() as usize;
            Lf!("{weekday} at {at}", "{weekday} в {at}", weekday = weekdays()[wd])
        }
        _ => {
            let date = d.date_naive();
            if d.year() != local(now).year() { day_month_year(date) } else { day_month(date) }
        }
    }
}

/// Short for a row of a journal, newest first: the clock today, then the day. A clock of yesterday
/// under one of today read as if the rows were out of order.
pub fn journal_time(unix: u64, now: u64) -> String {
    let d = local(unix);
    match days_between(unix, now) {
        0 => clock(unix, false),
        1 => L("yest.", "вчера").to_owned(),
        _ => day_month(d.date_naive()).replace(' ', &NB.to_string()),
    }
}

/// Short for a table cell: "14:02" today, "yesterday", "Thu", "3 Dec", "3 Dec 2025".
pub fn when(unix: u64, now: u64) -> String {
    let d = local(unix);
    match days_between(unix, now) {
        0 => clock(unix, false),
        1 => L("yesterday", "вчера").to_owned(),
        2..=6 => weekdays()[d.weekday().num_days_from_sunday() as usize].to_owned(),
        _ if d.year() != local(now).year() => {
            day_month_year(d.date_naive())
        }
        _ => day_month(d.date_naive()),
    }
}

/// "2026-12-07" → the date.
pub fn parse_ymd(s: &str) -> Option<NaiveDate> {
    NaiveDate::parse_from_str(s, "%Y-%m-%d").ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, TEST_LOCK, set_lang};

    const KB: u64 = 1024;
    const MB: u64 = 1024 * KB;
    const GB: u64 = 1024 * MB;

    #[test]
    fn sizes_use_binary_units() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        assert_eq!(bytes(0), "0\u{a0}B");
        assert_eq!(bytes(512), "512\u{a0}B");
        assert_eq!(bytes(1536), "1.5\u{a0}KB");
        assert_eq!(bytes(64 * GB), "64.0\u{a0}GB");
        assert_eq!(bytes(182 * GB), "182\u{a0}GB");
        // 1023.5 KB would read "1024 KB": it moves up a unit.
        assert_eq!(bytes(1023 * KB + 512), "1.0\u{a0}MB");
        set_lang(Lang::Ru);
        assert_eq!(bytes(1536), "1,5\u{a0}КБ");
        assert_eq!(speed(1536), "1,5\u{a0}КБ/с");
        set_lang(Lang::En);
    }

    #[test]
    fn speeds_and_ratios() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        assert_eq!(speed(0), "—");
        assert_eq!(speed(2 * MB), "2.0\u{a0}MB/s");
        assert_eq!(speed_parts(2 * MB), ("2.0".to_owned(), "MB/s".to_owned()));
        assert_eq!(ratio(0.05), "0.05×");
        assert_eq!(ratio(1.4), "1.4×");
        assert_eq!(ratio(12.2), "12×");
        assert_eq!(ratio(f64::INFINITY), "—");
        // toFixed rounds an exact tie up.
        assert_eq!(ratio(0.25), "0.3×");
        // A copy milestone is said only once it is reached.
        assert_eq!(ratio(0.97), "0.97×");
        assert_eq!(ratio(0.9999), "0.99×");
        assert_eq!(ratio(1.0), "1.0×");
        assert_eq!(ratio(49.96), "49.9×");
        assert_eq!(ratio(50.0), "50×");
        assert_eq!(ratio(47.8), "48×");
        assert_eq!(ratio(34_000.2), "34,000×");
    }

    #[test]
    fn percents_never_claim_zero_or_full_too_early() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        assert_eq!(percent(0.0), "0%");
        assert_eq!(percent(0.004), "<1%");
        assert_eq!(percent(0.42), "42%");
        assert_eq!(percent(0.995), "99%");
        assert_eq!(percent(1.0), "100%");
        assert_eq!(percent(1.7), "100%");
        set_lang(Lang::Ru);
        assert_eq!(percent(0.42), "42\u{a0}%");
        set_lang(Lang::En);
    }

    #[test]
    fn durations_take_two_units_at_most() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        assert_eq!(duration(59), "59\u{a0}s");
        assert_eq!(duration(360), "6\u{a0}min");
        assert_eq!(duration(4800), "1\u{a0}h 20\u{a0}min");
        assert_eq!(duration(7200), "2\u{a0}h");
        assert_eq!(duration(2 * 86400 + 3 * 3600 + 59), "2\u{a0}d 3\u{a0}h");
        assert_eq!(duration(86400), "1\u{a0}d");
        set_lang(Lang::Ru);
        assert_eq!(duration(4800), "1\u{a0}ч 20\u{a0}мин");
        set_lang(Lang::En);
    }

    #[test]
    fn times_read_relative_to_now() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        let at = |y, m, d, h, min| {
            Local
                .with_ymd_and_hms(y, m, d, h, min, 0)
                .single()
                .unwrap()
                .timestamp() as u64
        };
        let now = at(2026, 12, 7, 15, 0);
        assert_eq!(ago(now - 30, now), "just now");
        assert_eq!(ago(now - 300, now), "5 min ago");
        assert_eq!(ago(at(2026, 12, 7, 9, 5), now), "today at 09:05");
        assert_eq!(ago(at(2026, 12, 6, 14, 2), now), "yesterday at 14:02");
        let thu = at(2026, 12, 3, 10, 0);
        assert_eq!(ago(thu, now), "Thu at 10:00");
        assert_eq!(ago(at(2026, 11, 3, 10, 0), now), "3 Nov");
        assert_eq!(ago(at(2025, 11, 3, 10, 0), now), "3 Nov 2025");
        assert_eq!(when(at(2026, 12, 7, 9, 5), now), "09:05");
        assert_eq!(when(at(2026, 12, 6, 9, 5), now), "yesterday");
        assert_eq!(when(thu, now), "Thu");
        assert_eq!(when(at(2026, 11, 3, 10, 0), now), "3 Nov");
        assert_eq!(when(at(2025, 11, 3, 10, 0), now), "3 Nov 2025");
        assert_eq!(journal_time(at(2026, 12, 7, 0, 5), now), "00:05");
        assert_eq!(journal_time(at(2026, 12, 6, 23, 50), now), "yest.", "no clock out of order");
        assert_eq!(journal_time(at(2026, 11, 3, 10, 0), now), "3\u{a0}Nov");
        let date = parse_ymd("2026-12-08").unwrap();
        assert_eq!(day(date), "Tue, 8 Dec");
        set_lang(Lang::Ru);
        assert_eq!(day(date), "вт, 8 дек");
        assert_eq!(ago(at(2026, 12, 6, 14, 2), now), "вчера в 14:02");
        set_lang(Lang::En);
    }
}

#[cfg(test)]
mod eta_tests {
    use super::*;
    use crate::i18n::{Lang, TEST_LOCK, set_lang};

    #[test]
    fn eta_shows_seconds_only_when_asked() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::En);
        assert_eq!(eta_with_seconds(42), "42\u{a0}s");
        assert_eq!(eta_with_seconds(80), "1\u{a0}min 20\u{a0}s");
        assert_eq!(eta_with_seconds(3600 + 65), "1\u{a0}h 1\u{a0}min 5\u{a0}s");
        assert_eq!(eta_with_seconds(2 * 86400 + 5), duration(2 * 86400 + 5));
        set_lang(Lang::Ru);
        assert_eq!(eta_with_seconds(80), "1\u{a0}мин 20\u{a0}с");
        set_lang(Lang::En);
        set_eta_seconds(false);
        assert_eq!(eta(80), duration(80));
    }
}
