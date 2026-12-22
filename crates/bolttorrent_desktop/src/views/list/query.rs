//! The conditions of the search box: `size:>1gb`, `ratio:<1`, `tag:linux`, `-tracker:example`,
//! in English or in Russian (`размер:>1гб`), among plain words of the name. A word that only
//! looks like a condition ("Dune: Part Two") stays a word of the name.

use crate::{
    api::Torrent,
    i18n::L,
    views::classic::{Status, site},
};

#[derive(Clone, Copy, Debug, PartialEq)]
enum Field {
    Category,
    Tag,
    Tracker,
    Folder,
    State,
    Size,
    Ratio,
    Progress,
    Down,
    Up,
    /// Days since it was added.
    Added,
}

/// The names of each field, the one the hints write first in each language.
const FIELDS: [(Field, &[&str]); 11] = [
    (Field::Category, &["cat", "категория", "category", "кат"]),
    (Field::Tag, &["tag", "метка", "tags", "метки", "тег"]),
    (Field::Tracker, &["tracker", "трекер"]),
    (Field::Folder, &["folder", "папка", "path", "путь"]),
    (Field::State, &["state", "статус", "status", "состояние"]),
    (Field::Size, &["size", "размер"]),
    (Field::Ratio, &["ratio", "рейтинг"]),
    (Field::Progress, &["progress", "прогресс", "готово", "done"]),
    (Field::Down, &["down", "загрузка", "приём", "прием"]),
    (Field::Up, &["up", "отдача"]),
    (Field::Added, &["added", "добавлен", "age", "возраст"]),
];

#[derive(Clone, Debug, PartialEq)]
enum Want {
    Text(String),
    /// From, to; both ends belong to it.
    Between(f64, f64),
    Status(Status),
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Term {
    field: Field,
    want: Want,
    not: bool,
}

/// What the box says, taken apart: the conditions, the words the name has, the words it has not.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Parsed {
    pub terms: Vec<Term>,
    pub words: Vec<String>,
    pub not: Vec<String>,
}

/// Splits at the spaces outside quotes; the quotes themselves go.
fn split(text: &str) -> Vec<String> {
    let mut out = vec![String::new()];
    let mut quoted = false;
    for c in text.chars() {
        match c {
            '"' | '«' | '»' | '“' | '”' => quoted = !quoted,
            c if c.is_whitespace() && !quoted => out.push(String::new()),
            c => out.last_mut().expect("one is always there").push(c),
        }
    }
    out.retain(|s| !s.is_empty());
    out
}

/// "1.5gb", "700 мб" without the space, "20" → a plain number; `per` is what a bare number
/// counts in.
fn number(s: &str, per: f64) -> Option<f64> {
    let s = s.trim_end_matches("/s").trim_end_matches("/с").trim_end_matches('%');
    let cut = s
        .find(|c: char| !c.is_ascii_digit() && c != '.' && c != ',')
        .unwrap_or(s.len());
    let n: f64 = s[..cut].replace(',', ".").parse().ok()?;
    let k = 1024f64;
    let unit = match &s[cut..] {
        "" => per,
        "b" | "б" => 1.,
        "k" | "kb" | "к" | "кб" => k,
        "m" | "mb" | "м" | "мб" => k * k,
        "g" | "gb" | "г" | "гб" => k * k * k,
        "t" | "tb" | "т" | "тб" => k * k * k * k,
        "d" | "д" | "дн" => 1.,
        "w" | "н" | "нед" => 7.,
        "x" | "×" => 1.,
        _ => return None,
    };
    Some(n * unit)
}

/// ">1gb", "<=700mb", "1gb..4gb", "=2"; a bare number means at least that.
fn between(s: &str, per: f64) -> Option<Want> {
    if let Some((a, b)) = s.split_once("..") {
        return Some(Want::Between(number(a, per)?, number(b, per)?));
    }
    let up = f64::INFINITY;
    let (from, to) = if let Some(r) = s.strip_prefix(">=") {
        (number(r, per)?, up)
    } else if let Some(r) = s.strip_prefix("<=") {
        (0., number(r, per)?)
    } else if let Some(r) = s.strip_prefix('>') {
        let n = number(r, per)?;
        (n + n.abs() * 1e-9 + 1e-9, up)
    } else if let Some(r) = s.strip_prefix('<') {
        let n = number(r, per)?;
        (f64::NEG_INFINITY, n - n.abs() * 1e-9 - 1e-9)
    } else if let Some(r) = s.strip_prefix('=') {
        // What the table shows as this number: half a step of its last digit around it.
        let n = number(r, per)?;
        (n * 0.995 - 1e-9, n * 1.005 + 1e-9)
    } else {
        (number(s, per)?, up)
    };
    Some(Want::Between(from, to))
}

/// A state by the first letters of its name in either language.
fn status(s: &str) -> Option<Status> {
    const NAMES: [(Status, &[&str]); 9] = [
        (Status::Active, &["active", "активные", "активна"]),
        (Status::Downloading, &["downloading", "качается", "качаются", "загрузка"]),
        (Status::Seeding, &["seeding", "раздаётся", "раздаются", "раздается", "раздача"]),
        (Status::Completed, &["completed", "завершены", "завершён", "завершен", "done", "готово"]),
        (Status::Paused, &["paused", "пауза", "на паузе", "stopped", "остановлены", "остановлена"]),
        (Status::Queued, &["queued", "очередь", "в очереди"]),
        (Status::Stalled, &["stalled", "застряли", "застрял", "стоит"]),
        (Status::Checking, &["checking", "moving", "проверка", "перенос"]),
        (Status::Errors, &["errors", "ошибки", "ошибка"]),
    ];
    if s.chars().count() < 2 {
        return None;
    }
    NAMES
        .into_iter()
        .find(|(_, names)| names.iter().any(|n| n.starts_with(s)))
        .map(|(x, _)| x)
}

fn term(word: &str) -> Option<Term> {
    let (not, word) = match word.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, word),
    };
    let (key, value) = word.split_once(':')?;
    if value.is_empty() {
        return None;
    }
    let field = FIELDS.iter().find(|(_, names)| names.contains(&key))?.0;
    let mb = 1024. * 1024.;
    let want = match field {
        Field::Category | Field::Tag | Field::Tracker | Field::Folder => {
            Want::Text(value.to_owned())
        }
        Field::State => Want::Status(status(value)?),
        // A bare number: gigabytes of a size, megabytes a second of a speed.
        Field::Size => between(value, mb * 1024.)?,
        Field::Down | Field::Up => between(value, mb)?,
        Field::Ratio | Field::Progress | Field::Added => between(value, 1.)?,
    };
    Some(Term { field, want, not })
}

pub(super) fn parse(text: &str) -> Parsed {
    let mut p = Parsed::default();
    for w in split(text) {
        match (term(&w), w.strip_prefix('-')) {
            (Some(t), _) => p.terms.push(t),
            // A lone dash is a letter of a name ("Artist - Album").
            (None, Some("")) => {}
            (None, Some(no)) => p.not.push(no.to_owned()),
            (None, None) => p.words.push(w),
        }
    }
    p
}

impl Term {
    /// `now`: the unix time the age is counted from.
    pub fn matches(&self, t: &Torrent, now: u64) -> bool {
        let yes = match &self.want {
            Want::Status(s) => s.passes(t),
            Want::Text(q) => {
                let has = |s: &str| s.to_lowercase().contains(q.as_str());
                let none = matches!(q.as_str(), "none" | "нет" | "-");
                match self.field {
                    Field::Category if none => t.category.is_none(),
                    Field::Category => t.category.as_deref().is_some_and(has),
                    Field::Tag if none => t.tags.is_empty(),
                    Field::Tag => t.tags.iter().any(|s| has(s)),
                    Field::Tracker if none => t.trackers.is_empty(),
                    Field::Tracker => t.trackers.iter().any(|x| has(&x.host) || has(&site(&x.host))),
                    _ => has(&t.folder),
                }
            }
            Want::Between(a, b) => {
                let v = match self.field {
                    Field::Size => t.selected_bytes as f64,
                    Field::Ratio => crate::present::copies(t),
                    Field::Progress => super::sort::share_of(t).0 * 100.,
                    Field::Down => t.down_bps as f64,
                    Field::Up => t.up_bps as f64,
                    _ => now.saturating_sub(t.added_unix) as f64 / 86400.,
                };
                v >= *a && v <= *b
            }
        };
        yes != self.not
    }
}

/// The examples the search box offers: what it finds and what to type.
pub fn examples() -> [(&'static str, &'static str); 10] {
    [
        (L("Larger than 1 GB", "Больше 1 ГБ"), L("size:>1gb", "размер:>1гб")),
        (L("Ratio under 1", "Рейтинг меньше 1"), L("ratio:<1", "рейтинг:<1")),
        (L("Added this week", "Добавлены за неделю"), L("added:<7d", "добавлен:<7д")),
        (L("Not finished", "Не докачаны"), L("progress:<100", "прогресс:<100")),
        (L("Faster than 1 MB/s", "Быстрее 1 МБ/с"), L("down:>1mb", "загрузка:>1мб")),
        (L("By state", "По статусу"), L("state:", "статус:")),
        (L("By category", "По категории"), L("cat:", "категория:")),
        (L("By tag", "По метке"), L("tag:", "метка:")),
        (L("By tracker", "По трекеру"), L("tracker:", "трекер:")),
        (L("By folder", "По папке"), L("folder:", "папка:")),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::{Kind, StateName},
        views::list::sort::tests::torrent,
    };

    const GB: u64 = 1024 * 1024 * 1024;

    fn hit(t: &Torrent, q: &str) -> bool {
        let p = parse(&q.to_lowercase());
        let name = t.name.to_lowercase();
        p.terms.iter().all(|x| x.matches(t, 100 * 86400))
            && p.words.iter().all(|w| name.contains(w.as_str()))
            && !p.not.iter().any(|w| name.contains(w.as_str()))
    }

    #[test]
    fn conditions_narrow_the_list() {
        let mut t = torrent("Ubuntu 24.04 desktop", Kind::Intake, StateName::Downloading);
        t.selected_bytes = 5 * GB;
        t.progress_bytes = GB;
        t.down_bps = 3 * 1024 * 1024;
        t.category = Some("Linux ISO".into());
        t.tags = vec!["work".into(), "Big".into()];
        t.folder = "D:\\Torrents\\linux".into();
        t.added_unix = 98 * 86400;
        for q in [
            "size:>1gb",
            "размер:>1гб",
            "size:4gb..6gb",
            "size:5",
            "ubuntu desktop",
            "desktop size:<6gb ubuntu",
            "cat:linux",
            "cat:\"linux iso\"",
            "категория:«linux iso»",
            "tag:big -tag:small",
            "folder:torrents",
            "state:down",
            "статус:качается",
            "progress:<100",
            "down:>1mb",
            "added:<7d",
            "added:<1w",
            "-debian",
            "tracker:none",
        ] {
            assert!(hit(&t, q), "{q}");
        }
        for q in [
            "size:<1gb",
            "size:>5gb",
            "cat:films",
            "tag:none",
            "-tag:big",
            "state:paused",
            "ubuntu -desktop",
            "added:>7",
            "progress:100",
        ] {
            assert!(!hit(&t, q), "{q}");
        }
    }

    #[test]
    fn a_colon_in_a_name_is_not_a_condition() {
        let t = torrent("Dune: Part Two - 2024", Kind::Intake, StateName::Seeding);
        assert!(hit(&t, "dune: part"));
        assert!(hit(&t, "part two - 2024"));
        assert!(parse("size:big").terms.is_empty(), "not a size: a word");
        assert!(parse("http://x").terms.is_empty());
        assert_eq!(parse("tag:").words, ["tag:"], "still being typed");
    }

    #[test]
    fn every_example_is_understood() {
        let _g = crate::i18n::TEST_LOCK.lock();
        for lang in [crate::i18n::Lang::En, crate::i18n::Lang::Ru] {
            crate::i18n::set_lang(lang);
            for (_, q) in examples() {
                let q = if q.ends_with(':') {
                    format!("{q}{}", L("seeding", "раздаётся"))
                } else {
                    q.to_owned()
                };
                assert_eq!(parse(&q).terms.len(), 1, "{q}");
            }
        }
        crate::i18n::set_lang(crate::i18n::Lang::En);
    }
}
