//! What the achievements are called and how their progress reads, in both languages.

use crate::{
    api::{Award, AwardGroup, AwardState, Metric, Tier, Unit},
    format,
    i18n::{L, Lf, count, plural},
};

pub fn group_name(g: AwardGroup) -> &'static str {
    match g {
        AwardGroup::Sharing => L("Sharing", "Раздача"),
        AwardGroup::Intake => L("Downloads", "Загрузки"),
        AwardGroup::Network => L("Network", "Сеть"),
        AwardGroup::Constancy => L("Constancy", "Постоянство"),
        AwardGroup::Rarity => L("Rarity", "Редкость"),
        AwardGroup::Master => L("Mastery", "Мастер"),
        AwardGroup::Night => L("Night", "Ночные"),
        AwardGroup::Secret => L("Secret", "Секретные"),
    }
}

pub fn tier_name(t: Tier) -> &'static str {
    match t {
        Tier::Bronze => L("Bronze", "Бронза"),
        Tier::Silver => L("Silver", "Серебро"),
        Tier::Gold => L("Gold", "Золото"),
        Tier::Platinum => L("Platinum", "Платина"),
    }
}

/// Its name and how it is earned.
pub fn text(a: Award) -> (&'static str, &'static str) {
    match a {
        Award::FirstCopy => (
            L("First seed", "Первая раздача"),
            L(
                "Give away one whole copy of a torrent",
                "Отдать целую копию раздачи",
            ),
        ),
        Award::Copies10 => (
            L("Ten copies", "Десять копий"),
            L(
                "Give away 10 copies, all torrents together",
                "Отдать 10 копий — все раздачи вместе",
            ),
        ),
        Award::Copies100 => (
            L("A hundred copies", "Сто копий"),
            L(
                "Give away 100 copies, all torrents together",
                "Отдать 100 копий — все раздачи вместе",
            ),
        ),
        Award::Copies1000 => (
            L("A thousand copies", "Тысяча копий"),
            L(
                "Give away 1000 copies, all torrents together",
                "Отдать 1000 копий — все раздачи вместе",
            ),
        ),
        Award::Copies10000 => (
            L("Ten thousand copies", "Десять тысяч копий"),
            L(
                "Give away 10,000 copies, all torrents together",
                "Отдать 10\u{a0}000 копий — все раздачи вместе",
            ),
        ),
        Award::Ratio2 => (
            L("Twice over", "Вдвойне"),
            L("Reach ratio 2 on one torrent", "Рейтинг 2 на одной раздаче"),
        ),
        Award::Ratio5 => (
            L("Fivefold", "Впятеро"),
            L("Reach ratio 5 on one torrent", "Рейтинг 5 на одной раздаче"),
        ),
        Award::Ratio10 => (
            L("Tenfold", "Вдесятеро"),
            L(
                "Reach ratio 10 on one torrent",
                "Рейтинг 10 на одной раздаче",
            ),
        ),
        Award::Ratio50 => (
            L("Fiftyfold", "Полсотни"),
            L("Reach ratio 50 on one torrent", "Рейтинг 50 на одной раздаче"),
        ),
        Award::Ratio100 => (
            L("Hundredfold", "Стократно"),
            L("Reach ratio 100 on one torrent", "Рейтинг 100 на одной раздаче"),
        ),
        Award::Up100G => (
            L("A hundred gigabytes", "Сто гигабайт"),
            L("Upload 100 GB in all", "Отдать 100 ГБ за всё время"),
        ),
        Award::Up1T => (
            L("Terabyte", "Терабайт"),
            L("Upload 1 TB in all", "Отдать 1 ТБ за всё время"),
        ),
        Award::Up10T => (
            L("Ten terabytes", "Десять терабайт"),
            L("Upload 10 TB in all", "Отдать 10 ТБ за всё время"),
        ),
        Award::Up100T => (
            L("A hundred terabytes", "Сто терабайт"),
            L("Upload 100\u{a0}TB in all", "Отдать 100\u{a0}ТБ за всё время"),
        ),
        Award::FirstDownload => (
            L("First download", "Первая загрузка"),
            L(
                "Download a torrent to the end",
                "Скачать раздачу до конца",
            ),
        ),
        Award::Downloads10 => (
            L("Ten downloads", "Десять загрузок"),
            L("Download 10 torrents", "Скачать 10 раздач"),
        ),
        Award::Downloads100 => (
            L("A hundred downloads", "Сто загрузок"),
            L("Download 100 torrents", "Скачать 100 раздач"),
        ),
        Award::Downloads1000 => (
            L("A thousand downloads", "Тысяча загрузок"),
            L("Download 1000 torrents", "Скачать 1000 раздач"),
        ),
        Award::Down100G => (
            L("Stocked up", "Запасы"),
            L("Download 100 GB in all", "Скачать 100 ГБ за всё время"),
        ),
        Award::Down1T => (
            L("Full pantry", "Полная кладовая"),
            L("Download 1 TB in all", "Скачать 1 ТБ за всё время"),
        ),
        Award::Down10T => (
            L("Dragon's hoard", "Сокровищница"),
            L("Download 10\u{a0}TB in all", "Скачать 10\u{a0}ТБ за всё время"),
        ),
        Award::FirstIncoming => (
            L("Found you", "Вас нашли"),
            L(
                "A peer connects to your VPN seeding by itself",
                "Пир сам подключился к вашей раздаче через VPN",
            ),
        ),
        Award::AirDay => (
            L("A day on air", "Сутки в эфире"),
            L(
                "Seed through the VPN for 24 hours without a drop",
                "24 часа раздачи через VPN без обрыва",
            ),
        ),
        Award::AirWeek => (
            L("A week on air", "Неделя в эфире"),
            L(
                "Seed through the VPN for 7 days without a drop",
                "7 дней раздачи через VPN без обрыва",
            ),
        ),
        Award::AirMonth => (
            L("A month on air", "Месяц в эфире"),
            L(
                "Seed through the VPN for 30 days without a drop",
                "30 дней раздачи через VPN без обрыва",
            ),
        ),
        Award::Crowd25 => (
            L("Company", "Компания"),
            L(
                "25 peers connected at once",
                "25 пиров на связи одновременно",
            ),
        ),
        Award::Crowd100 => (
            L("Crowd", "Толпа"),
            L(
                "100 peers connected at once",
                "100 пиров на связи одновременно",
            ),
        ),
        Award::Streak7 => (
            L("A week straight", "Неделя подряд"),
            L("Upload 7 days in a row", "Отдавать 7 дней подряд"),
        ),
        Award::Streak30 => (
            L("Marathon", "Марафон"),
            L("Upload 30 days in a row", "Отдавать 30 дней подряд"),
        ),
        Award::Streak100 => (
            L("A hundred days", "Сто дней"),
            L("Upload 100 days in a row", "Отдавать 100 дней подряд"),
        ),
        Award::Streak365 => (
            L("A whole year", "Целый год"),
            L("Upload 365 days in a row", "Отдавать 365 дней подряд"),
        ),
        Award::Veteran => (
            L("Old-timer", "Старожил"),
            L(
                "A year since the first day in the history",
                "Год с первого дня в истории",
            ),
        ),
        Award::Veteran2 => (
            L("Two years", "Два года"),
            L("Two years since the first day in the history", "Два года с первого дня в истории"),
        ),
        Award::Veteran3 => (
            L("Three years", "Три года"),
            L("Three years since the first day in the history", "Три года с первого дня в истории"),
        ),
        Award::Rescuer => (
            L("Rescuer", "Спасатель"),
            L(
                "Give a whole copy of a torrent that has one seed at most",
                "Отдать целую копию раздачи, у которой не больше одного сида",
            ),
        ),
        Award::Rescuer10 => (
            L("Rescue service", "Служба спасения"),
            L(
                "Give whole copies of 10 torrents that have one seed at most",
                "Отдать целые копии десяти раздач, у которых не больше одного сида",
            ),
        ),
        Award::LastSeed => (
            L("Last seed", "Последний сид"),
            L(
                "Seed a torrent for 24 hours as its only seed",
                "Сутки раздавать, когда других сидов нет",
            ),
        ),
        Award::Feeds => (
            L("Subscribed", "Подписка"),
            L("Add an RSS feed and a rule", "Добавить RSS-ленту и правило"),
        ),
        Award::Seeker => (
            L("Seeker", "Сыщик"),
            L("Connect a search indexer", "Подключить индексатор поиска"),
        ),
        Award::Author => (
            L("Author", "Автор"),
            L("Create a .torrent of your own", "Создать свой .torrent"),
        ),
        Award::Timetable => (
            L("On schedule", "По расписанию"),
            L("Turn on the speed schedule", "Включить расписание скорости"),
        ),
        Award::Order => (
            L("Tidy", "Порядок"),
            L(
                "Give a torrent a category or a tag",
                "Дать раздаче категорию или метку",
            ),
        ),
        Award::NightShift => (
            L("Night shift", "Ночная смена"),
            L(
                "Upload between 1 and 5 a.m.",
                "Отдавать между часом и пятью утра",
            ),
        ),
        Award::NightOwl => (
            L("Night owl", "Сова"),
            L("30 nights with upload", "30 ночей с отдачей"),
        ),
        Award::Night100 => (
            L("Lighthouse", "Маяк"),
            L("100 nights with upload", "100 ночей с отдачей"),
        ),
        Award::Phoenix => (
            L("Phoenix", "Феникс"),
            L(
                "VPN seeding came back after its adapter was lost",
                "Раздача через VPN вернулась после потери адаптера",
            ),
        ),
        Award::SuperSeed => (
            L("Super seed", "Суперсид"),
            L("Turn on super seeding", "Включить суперсидирование"),
        ),
        Award::Hush => (
            L("Still waters", "Тише воды"),
            L(
                "Turn on the quiet speed mode",
                "Включить тихий режим скорости",
            ),
        ),
        Award::Lightspeed => (
            L("Lightspeed", "Сверхсвет"),
            L("Reach 100 MB/s", "Разогнаться до 100 МБ/с"),
        ),
        Award::Sprint => (
            L("Sprinter", "Спринтер"),
            L(
                "Download 100\u{a0}MB or more in under a minute",
                "Скачать раздачу от 100\u{a0}МБ быстрее чем за минуту",
            ),
        ),
        Award::Midnight => (
            L("Cuckoo", "Кукушка"),
            L(
                "A download finishes at midnight, 00:00",
                "Загрузка закончилась ровно в полночь, в 00:00",
            ),
        ),
        Award::AllDay => (
            L("Round the clock", "Белка в колесе"),
            L("Upload in every hour of one day", "Отдавать каждый час целые сутки"),
        ),
        Award::BigCatch => (
            L("Big catch", "Большой улов"),
            L("Finish 10 downloads in one day", "Скачать 10 раздач за один день"),
        ),
        Award::Patience => (
            L("Slow and steady", "Тише едешь"),
            L(
                "Finish a download a month after adding it",
                "Докачать раздачу через месяц после добавления",
            ),
        ),
        Award::Whale => (
            L("Whale", "Кит"),
            L("Download a torrent of 100\u{a0}GB or more", "Скачать раздачу от 100\u{a0}ГБ"),
        ),
        Award::Ant => (
            L("Ant", "Муравей"),
            L(
                "Give away a whole copy of a torrent under 1\u{a0}MB",
                "Отдать целую копию раздачи меньше 1\u{a0}МБ",
            ),
        ),
        Award::Jackpot => (
            L("Jackpot", "Джекпот"),
            L("Upload 777\u{a0}GB in all", "Отдать 777\u{a0}ГБ за всё время"),
        ),
        Award::Balance => (
            L("Balance", "Равновесие"),
            L(
                "Upload exactly as much as you have downloaded",
                "Отдать ровно столько, сколько скачано",
            ),
        ),
        Award::Faithful => (
            L("Faithful friend", "Верный друг"),
            L("Still seed a torrent a year later", "Через год всё ещё раздавать ту же раздачу"),
        ),
        Award::FullMoon => (
            L("Full moon", "Полнолуние"),
            L("Upload on the night of a full moon", "Отдавать ночью в полнолуние"),
        ),
        Award::Friday13 => (
            L("Black cat", "Чёрный кот"),
            L("Upload on Friday the 13th", "Отдавать в пятницу, 13-го"),
        ),
        Award::LeapDay => (
            L("Leap day", "Високосный"),
            L("Upload on the 29th of February", "Отдавать 29 февраля"),
        ),
        Award::NewYear => (
            L("New Year's seed", "Новогодний"),
            L("Upload on the 1st of January", "Раздавать 1 января"),
        ),
        Award::Anniversary => (
            L("Anniversary", "Годовщина"),
            L(
                "Open the awards on the anniversary of your first day",
                "Открыть награды в годовщину первого дня",
            ),
        ),
    }
}

/// A secret one not earned yet shows only that it exists.
pub fn hidden(s: &AwardState) -> bool {
    s.secret() && !s.earned()
}

/// The name, or ??? for a hidden secret.
pub fn name(s: &AwardState) -> &'static str {
    if hidden(s) { "???" } else { text(s.award).0 }
}

/// How it is earned, or a hint for a hidden secret.
pub fn rule_text(s: &AwardState) -> &'static str {
    hint(s).unwrap_or(text(s.award).1)
}

/// What a secret not found yet says of itself: a few words to think about, never the rule.
/// None: it is no secret, or no longer one.
pub fn hint(s: &AwardState) -> Option<&'static str> {
    if !hidden(s) {
        return None;
    }
    Some(match s.award {
        Award::Phoenix => L("Fall, and rise again", "Упасть и подняться"),
        Award::SuperSeed => L("A hero in disguise", "Герой под маской"),
        Award::Hush => L("Hush now…", "Чш-ш-ш…"),
        Award::Lightspeed => L("Faster than the wind", "Быстрее ветра"),
        Award::Sprint => L("Blink and you miss it", "Не успеешь моргнуть"),
        Award::Midnight => L("When the clock strikes", "Когда пробьют часы"),
        Award::AllDay => L("No time to sleep", "Ни минуты покоя"),
        Award::BigCatch => L("A day for the greedy", "День большого аппетита"),
        Award::Patience => L("Good things take time", "Терпение и труд"),
        Award::Whale => L("A big ship, deep water", "Большому кораблю…"),
        Award::Ant => L("Small but mighty", "Мал золотник"),
        Award::Jackpot => L("Three of a kind", "Три топора"),
        Award::Balance => L("Fair is fair", "Долг платежом красен"),
        Award::Faithful => L("Through thick and thin", "Не бросит и через год"),
        Award::FullMoon => L("Something howls out there", "Кто-то воет в ночи"),
        Award::Friday13 => L("An unlucky number", "Несчастливое число"),
        Award::LeapDay => L("Rarer than a birthday", "Реже дня рождения"),
        Award::NewYear => L("Under the fireworks", "Под бой курантов"),
        Award::Anniversary => L("Come back on the day", "Загляните в тот же день"),
        _ => L("A secret", "Секрет"),
    })
}

fn amount(unit: Unit, v: u64) -> String {
    match unit {
        Unit::Bytes => format::bytes(v),
        Unit::Speed => format::speed(v),
        Unit::Seconds => hours(v),
        Unit::Ratio => format::ratio(v as f64 / 100.),
        Unit::Copies => {
            let x = v as f64 / 100.;
            let s = if x < 10. {
                format!("{:.1}", (x * 10.).floor() / 10.)
            } else {
                return grouped(x as u64);
            };
            format::decimal(s)
        }
        Unit::Count | Unit::Days | Unit::Steps | Unit::Flag => grouped(v),
    }
}

/// A whole number; five digits and more stand in threes: "10 000", "10,000".
pub fn grouped(v: u64) -> String {
    if v < 10_000 { v.to_string() } else { format::grouped(v) }
}

/// "5 h", "3 d 4 h": whole hours, days past two of them.
fn hours(secs: u64) -> String {
    let h = secs / 3600;
    let (hh, dd) = (L("h", "ч"), L("d", "дн"));
    if h < 48 {
        format!("{h} {hh}")
    } else if h.is_multiple_of(24) {
        format!("{} {dd}", h / 24)
    } else {
        format!("{} {dd} {} {hh}", h / 24, h % 24)
    }
}

/// Round amounts read without a decimal, the target and the value alike: "1 TB", "2×",
/// "0 of 10 copies" (not "0.0"), while "4.2 of 10 copies" keeps its tenth.
fn round(a: String) -> String {
    let a = a
        .replacen(".0\u{a0}", "\u{a0}", 1)
        .replacen(",0\u{a0}", "\u{a0}", 1)
        .replacen(".0×", "×", 1)
        .replacen(",0×", "×", 1);
    match a.strip_suffix(".0").or_else(|| a.strip_suffix(",0")) {
        Some(whole) => whole.to_owned(),
        None => a,
    }
}

/// "412 GB of 1 TB", "23 of 30 days", "×1.4 of ×2"; None for what is simply done or not.
pub fn progress(s: &AwardState) -> Option<String> {
    // Done-or-not, and a first of something ("0 of 1"), read better as words.
    let first = s.unit == Unit::Count && s.target == 1;
    if s.unit == Unit::Flag || first || hidden(s) {
        return None;
    }
    let value = s.value.min(s.target);
    let of = L("of", "из");
    let t = round(amount(s.unit, s.target));
    let v = round(amount(s.unit, value));
    Some(match s.unit {
        Unit::Days => {
            let days = plural(s.target, ["day", "days"], ["дня", "дней", "дней"]);
            format!("{v} {of} {t} {days}")
        }
        Unit::Copies => {
            let copies = L("copies", "копий");
            format!("{v} {of} {t} {copies}")
        }
        _ => format!("{v} {of} {t}"),
    })
}

/// What is still to be done for an award ahead, in the words of the thing itself: "1 day to go",
/// «Ещё 78 копий». `value`: where it stands now (a streak that broke begins anew, whatever the
/// record is).
pub fn left(s: &AwardState, value: u64) -> String {
    let n = s.target.saturating_sub(value).max(1);
    let whole = |n: u64, en: [&str; 2], ru: [&str; 3]| match grouped(n) {
        digits if digits.len() > 4 => format!("{digits} {}", plural(n, en, ru)),
        _ => count(n, en, ru),
    };
    let days = |n: u64| whole(n, ["day", "days"], ["день", "дня", "дней"]);
    // Hundredths of a copy; a ratio is copies too, of one torrent.
    let copies = |n: u64| {
        let tenths = n.div_ceil(10);
        if tenths >= 100 || tenths.is_multiple_of(10) {
            return whole(tenths.div_ceil(10), ["copy", "copies"], ["копия", "копии", "копий"]);
        }
        let n = format::decimal(format!("{}.{}", tenths / 10, tenths % 10));
        Lf!("{n} copies", "{n} копии")
    };
    let what = match (s.award.rule().metric, s.unit) {
        (Metric::Downloads, _) => whole(
            n,
            ["download", "downloads"],
            ["загрузка", "загрузки", "загрузок"],
        ),
        (Metric::Nights, _) => whole(n, ["night", "nights"], ["ночь", "ночи", "ночей"]),
        (Metric::Peers | Metric::Incoming, _) => {
            whole(n, ["peer", "peers"], ["пир", "пира", "пиров"])
        }
        (Metric::Rescued, _) => whole(
            n,
            ["torrent", "torrents"],
            ["раздача", "раздачи", "раздач"],
        ),
        (_, Unit::Days) => days(n),
        (_, Unit::Copies | Unit::Ratio) => copies(n),
        (_, Unit::Bytes) => round(format::bytes(n)),
        (_, Unit::Speed) => format::speed(n),
        (_, Unit::Seconds) => match n.div_ceil(3600) {
            h if h < 48 => whole(h, ["hour", "hours"], ["час", "часа", "часов"]),
            h => days(h.div_ceil(24)),
        },
        // Done or not, a setting to turn on: that is one step.
        (_, Unit::Steps | Unit::Flag | Unit::Count) => {
            whole(n, ["step", "steps"], ["шаг", "шага", "шагов"])
        }
    };
    Lf!("{what} to go", "Ещё {what}")
}

/// The month and year an award was earned: "Mar 2026" / "мар 2026".
pub fn earned_on(unix: u64) -> String {
    let d = format::local(unix).date_naive();
    format::day_month_year(d)
}

/// "Earned 12 of 40".
pub fn counter(earned: usize, all: usize) -> String {
    Lf!("Earned {earned} of {all}", "Получено {earned} из {all}")
}

/// The summary toast of several unlocks.
pub fn summary(n: usize, past: bool) -> String {
    let what = plural(
        n as u64,
        ["award", "awards"],
        ["награда", "награды", "наград"],
    );
    if past {
        return Lf!("From your history: {n} {awards}", "За прошлое: {n} {awards}", awards = what);
    }
    Lf!(
        "{n} new {awards}",
        "{n} {ru_new} {awards}",
        awards = what,
        ru_new = plural(n as u64, ["", ""], ["новая", "новые", "новых"]),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, TEST_LOCK, set_lang};

    fn state(award: Award, value: u64) -> AwardState {
        let r = award.rule();
        AwardState {
            award,
            group: r.group,
            tier: r.tier,
            unit: r.metric.unit(),
            value,
            target: r.target,
            earned_unix: None,
            past: false,
            seen: false,
        }
    }

    #[test]
    fn progress_reads_in_the_units_of_the_rule() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        assert_eq!(
            progress(&state(Award::Streak30, 23)).as_deref(),
            Some("23 из 30 дней")
        );
        assert_eq!(
            progress(&state(Award::Up1T, 412 << 30)).as_deref(),
            Some("412\u{a0}ГБ из 1\u{a0}ТБ")
        );
        assert_eq!(
            progress(&state(Award::Copies10, 420)).as_deref(),
            Some("4,2 из 10 копий")
        );
        assert_eq!(
            progress(&state(Award::Copies10000, 123_456)).as_deref(),
            Some("1234 из 10\u{a0}000 копий")
        );
        // Nothing yet reads as a whole zero, as the gallery's whole counts do.
        assert_eq!(
            progress(&state(Award::Copies10, 0)).as_deref(),
            Some("0 из 10 копий")
        );
        assert_eq!(
            progress(&state(Award::Ratio2, 140)).as_deref(),
            Some("1,4× из 2×")
        );
        assert_eq!(
            progress(&state(Award::Ratio2, 0)).as_deref(),
            Some("0× из 2×")
        );
        assert_eq!(
            progress(&state(Award::AirWeek, 31 * 3600)).as_deref(),
            Some("31 ч из 7 дн")
        );
        assert_eq!(progress(&state(Award::Timetable, 0)), None);
        // A hidden secret tells nothing.
        assert_eq!(progress(&state(Award::Lightspeed, 50 << 20)), None);
        assert_eq!(name(&state(Award::Lightspeed, 0)), "???");
        // Every secret teases with words of its own, and no hint gives a number away.
        let hints: Vec<&str> = Award::all().filter_map(|a| hint(&state(a, 0))).collect();
        let own: std::collections::HashSet<&&str> = hints.iter().collect();
        assert_eq!((hints.len(), own.len()), (19, 19));
        assert!(!hints.iter().any(|h| h.contains(|c: char| c.is_ascii_digit())));
        let mut found = state(Award::Jackpot, 0);
        found.earned_unix = Some(1);
        assert_eq!((hint(&found), rule_text(&found)), (None, text(Award::Jackpot).1));
        set_lang(Lang::En);
        assert_eq!(
            progress(&state(Award::Downloads10, 12)).as_deref(),
            Some("10 of 10")
        );
        assert_eq!(summary(9, true), "From your history: 9 awards");
        set_lang(Lang::Ru);
        assert_eq!(summary(2, false), "2 новые награды");
        assert_eq!(summary(5, true), "За прошлое: 5 наград");
        assert_eq!(summary(21, true), "За прошлое: 21 награда");
    }

    /// What is left reads as a thing to do, never as nothing, and never as less than it is.
    #[test]
    fn what_is_left_reads_in_the_words_of_the_award() {
        let _g = TEST_LOCK.lock();
        let is = |award: Award, value: u64, ru: &str, en: &str| {
            let s = state(award, value);
            set_lang(Lang::Ru);
            assert_eq!(left(&s, value), ru, "{award:?}");
            set_lang(Lang::En);
            assert_eq!(left(&s, value), en, "{award:?}");
        };
        is(Award::Veteran, 364, "Ещё 1 день", "1 day to go");
        is(Award::Streak30, 24, "Ещё 6 дней", "6 days to go");
        is(Award::Copies100, 2_200, "Ещё 78 копий", "78 copies to go");
        is(Award::Copies10, 420, "Ещё 5,8 копии", "5.8 copies to go");
        is(Award::Copies10, 904, "Ещё 1 копия", "1 copy to go");
        is(Award::Copies10, 895, "Ещё 1,1 копии", "1.1 copies to go");
        is(Award::Copies10000, 0, "Ещё 10\u{a0}000 копий", "10,000 copies to go");
        is(Award::FirstCopy, 30, "Ещё 0,7 копии", "0.7 copies to go");
        is(Award::Up1T, 412 << 30, "Ещё 612\u{a0}ГБ", "612\u{a0}GB to go");
        is(Award::Up1T, 0, "Ещё 1\u{a0}ТБ", "1\u{a0}TB to go");
        is(Award::Downloads10, 9, "Ещё 1 загрузка", "1 download to go");
        is(Award::NightOwl, 3, "Ещё 27 ночей", "27 nights to go");
        is(Award::Crowd100, 57, "Ещё 43 пира", "43 peers to go");
        is(Award::Rescuer10, 3, "Ещё 7 раздач", "7 torrents to go");
        is(Award::AirDay, 10 * 3600 + 1, "Ещё 14 часов", "14 hours to go");
        is(Award::AirWeek, 31 * 3600, "Ещё 6 дней", "6 days to go");
        is(Award::Feeds, 1, "Ещё 1 шаг", "1 step to go");
        is(Award::Timetable, 0, "Ещё 1 шаг", "1 step to go");
        // Reached a moment ago, and the rules have not run yet.
        is(Award::Streak30, 30, "Ещё 1 день", "1 day to go");
        // Every award ahead has words, and in both languages none of them is nothing.
        for a in Award::all() {
            let s = state(a, 0);
            for (l, sign) in [(Lang::Ru, "Ещё "), (Lang::En, " to go")] {
                set_lang(l);
                let text = left(&s, 0);
                let number = text.split(|c: char| !c.is_ascii_digit()).find(|n| !n.is_empty());
                assert!(text.contains(sign) && number.is_some_and(|n| n != "0"), "{a:?}: {text}");
            }
        }
        set_lang(Lang::Ru);
    }
}
