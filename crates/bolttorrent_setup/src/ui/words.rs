//! Numbers, sizes, dates and paths in the window's words: a number and its unit joined by a no-break space, «113 МБ»;
//! paths shortened to `…\AppData\Local\Programs\BoltTorrent`.

use std::path::Path;

use bolttorrent_lang::numbers::decimal as marked;
use bolttorrent_setup::i18n::{L, Lc, Lf, plural};

const NBSP: char = '\u{a0}';

fn decimal(n: f64, places: usize) -> String {
    marked(format!("{n:.places$}"))
}

/// «113 МБ», «1,8 МБ», «212 ГБ», «640 КБ».
pub fn size(bytes: u64) -> String {
    let kb = bytes as f64 / 1024.;
    let mb = kb / 1024.;
    let gb = mb / 1024.;
    let (n, unit) = if gb >= 1. {
        (gb, L("GB", "ГБ"))
    } else if mb >= 1. {
        (mb, L("MB", "МБ"))
    } else {
        (kb.max(1.), L("KB", "КБ"))
    };
    let text = if n < 10. && (n - n.round()).abs() >= 0.05 {
        decimal(n, 1)
    } else {
        format!("{}", n.round() as u64)
    };
    format!("{text}{NBSP}{unit}")
}

/// Bytes as whole megabytes of `total`: «48 из 113 МБ».
pub fn of_size(done: u64, total: u64) -> String {
    let mb = |b: u64| (b as f64 / 1048576.).round() as u64;
    Lf!("{done} of {total}", "{done} из {total}", done = mb(done), total = size(total))
}

/// «37 раздач» / «37 seeds».
pub fn seeds(n: usize) -> String {
    format!("{n}{NBSP}{}", plural(n as u64, ["seed", "seeds"], ["раздача", "раздачи", "раздач"]))
}

/// «Заменён 1 файл» / «1 file replaced».
pub fn files_replaced(n: usize) -> String {
    let n = n as u64;
    Lf!(
        "{n} {files}",
        "{ru_verb} {n}\u{a0}{ru_files}",
        files = plural(n, ["file replaced", "files replaced"], ["", "", ""]),
        ru_files = plural(n, ["", ""], ["файл", "файла", "файлов"]),
        ru_verb = plural(n, ["", ""], ["Заменён", "Заменено", "Заменено"]),
    )
}

const AFTER_A_DAY: &str = "a month after its day, as in “27 January”";

/// yyyymmdd → «15 декабря 2026» / «December 15, 2026».
pub fn date(ymd: &str) -> Option<String> {
    if ymd.len() != 8 || !ymd.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let (y, m, d) = (&ymd[..4], ymd[4..6].parse::<usize>().ok()?, ymd[6..].parse::<u32>().ok()?);
    if !(1..=12).contains(&m) || !(1..=31).contains(&d) {
        return None;
    }
    let month = [
        Lc(AFTER_A_DAY, "January", "января"), Lc(AFTER_A_DAY, "February", "февраля"), Lc(AFTER_A_DAY, "March", "марта"), Lc(AFTER_A_DAY, "April", "апреля"),
        Lc(AFTER_A_DAY, "May", "мая"), Lc(AFTER_A_DAY, "June", "июня"), Lc(AFTER_A_DAY, "July", "июля"), Lc(AFTER_A_DAY, "August", "августа"),
        Lc(AFTER_A_DAY, "September", "сентября"), Lc(AFTER_A_DAY, "October", "октября"), Lc(AFTER_A_DAY, "November", "ноября"), Lc(AFTER_A_DAY, "December", "декабря"),
    ][m - 1];
    // translators: A date with the whole name of its month: "December 15, 2026".
    Some(Lf!("{month} {d}, {y}", "{d}\u{a0}{month} {y}"))
}

/// The last `keep` parts of a path after «…\»: `…\AppData\Local\Programs\BoltTorrent`.
pub fn short_path(p: &Path, keep: usize) -> String {
    let parts: Vec<String> = p
        .components()
        .filter_map(|c| match c {
            std::path::Component::Normal(s) => Some(s.to_string_lossy().to_string()),
            _ => None,
        })
        .collect();
    if parts.len() <= keep {
        return p.display().to_string();
    }
    format!("…\\{}", parts[parts.len() - keep..].join("\\"))
}

/// «C:» of a path, if it has a drive letter.
pub fn drive(p: &Path) -> Option<String> {
    match p.components().next() {
        Some(std::path::Component::Prefix(pre)) => {
            let s = pre.as_os_str().to_string_lossy().to_string();
            let s = s.trim_start_matches("\\\\?\\").to_owned();
            (s.len() == 2 && s.ends_with(':')).then_some(s.to_uppercase())
        }
        _ => None,
    }
}

/// «2.0.0» of «2.0.0+b5621ea».
pub fn version(v: &str) -> &str {
    v.split('+').next().unwrap_or(v)
}

/// «b5621ea» of «2.0.0+b5621ea».
pub fn build(v: &str) -> Option<&str> {
    v.split_once('+').map(|(_, b)| b).filter(|b| !b.is_empty())
}

/// What Windows said, in plain words where there are some.
pub fn reason(e: &std::io::Error) -> String {
    match e.kind() {
        std::io::ErrorKind::PermissionDenied => L("access denied", "отказано в доступе").to_owned(),
        std::io::ErrorKind::NotFound => L("not found", "не найден").to_owned(),
        _ => e.to_string(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bolttorrent_setup::i18n::{Lang, set_lang};

    #[test]
    fn russian_words() {
        set_lang(Lang::Ru);
        assert_eq!(size(113 * 1048576), "113\u{a0}МБ");
        assert_eq!(size(1_887_437), "1,8\u{a0}МБ");
        assert_eq!(size(212 * 1073741824), "212\u{a0}ГБ");
        assert_eq!(seeds(37), "37\u{a0}раздач");
        assert_eq!(seeds(21), "21\u{a0}раздача");
        assert_eq!(seeds(3), "3\u{a0}раздачи");
        assert_eq!(seeds(12), "12\u{a0}раздач");
        assert_eq!(files_replaced(1), "Заменён 1\u{a0}файл");
        assert_eq!(files_replaced(3), "Заменено 3\u{a0}файла");
        assert_eq!(date("20261215").as_deref(), Some("15\u{a0}декабря 2026"));
        assert_eq!(date("2026121"), None);
        assert_eq!(of_size(48 * 1048576, 113 * 1048576), "48 из 113\u{a0}МБ");
        set_lang(Lang::En);
        assert_eq!(size(1_887_437), "1.8\u{a0}MB");
        assert_eq!(seeds(1), "1\u{a0}seed");
        assert_eq!(date("20261215").as_deref(), Some("December 15, 2026"));
    }

    #[test]
    fn paths_and_versions() {
        let p = Path::new("C:\\Users\\you\\AppData\\Local\\Programs\\BoltTorrent");
        assert_eq!(short_path(p, 4), "…\\AppData\\Local\\Programs\\BoltTorrent");
        assert_eq!(short_path(p, 2), "…\\Programs\\BoltTorrent");
        assert_eq!(short_path(Path::new("D:\\BoltTorrent"), 4), "D:\\BoltTorrent");
        assert_eq!(drive(p).as_deref(), Some("C:"));
        assert_eq!(version("2.0.0+b5621ea"), "2.0.0");
        assert_eq!(build("2.0.0+b5621ea"), Some("b5621ea"));
        assert_eq!(build("2.1.0"), None);
    }
}
