//! The search tab's result filters, as qBittorrent has them: a text the name must hold, the
//! query's words in the name only or anywhere, seeds from–to and size from–to with units.
//! Pure functions, so they are tested without a window.

use crate::{
    api::{SavedFilter, SearchResult},
    i18n::L,
};

/// The size boxes' units: label and bytes.
pub const UNITS: [(&str, u64); 4] = [
    ("KiB", 1 << 10),
    ("MiB", 1 << 20),
    ("GiB", 1 << 30),
    ("TiB", 1 << 40),
];

/// The units in the reader's words.
pub fn unit_labels() -> Vec<String> {
    vec![
        L("KiB", "КБ").to_owned(),
        L("MiB", "МБ").to_owned(),
        L("GiB", "ГБ").to_owned(),
        L("TiB", "ТБ").to_owned(),
    ]
}

/// The plugins' categories in the reader's words, in `meta::CATEGORIES`' order.
pub fn category_labels() -> Vec<String> {
    [
        L("All categories", "Все категории"),
        L("Anime", "Аниме"),
        L("Books", "Книги"),
        L("Games", "Игры"),
        L("Movies", "Фильмы"),
        L("Music", "Музыка"),
        L("Pictures", "Изображения"),
        L("Software", "Программы"),
        L("TV shows", "Сериалы"),
    ]
    .iter()
    .map(|s| (*s).to_owned())
    .collect()
}

/// A count box: empty is None, else a whole number.
pub fn parse_count(text: &str) -> Result<Option<u32>, ()> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(None);
    }
    t.parse::<u32>().map(Some).map_err(|_| ())
}

/// A size box in `unit` (an index of `UNITS`): empty is None; "1,5" reads as 1.5.
pub fn parse_size(text: &str, unit: usize) -> Result<Option<u64>, ()> {
    let t = text.trim().replace(',', ".");
    if t.is_empty() {
        return Ok(None);
    }
    let v: f64 = t.parse().map_err(|_| ())?;
    if !v.is_finite() || v < 0. {
        return Err(());
    }
    let bytes = UNITS.get(unit).map_or(1, |u| u.1) as f64;
    Ok(Some((v * bytes).round() as u64))
}

/// A size in bytes as the box shows it in `unit`: "1.5", "700", "".
pub fn size_text(bytes: Option<u64>, unit: usize) -> String {
    let Some(b) = bytes else {
        return String::new();
    };
    let per = UNITS.get(unit).map_or(1, |u| u.1) as f64;
    let v = b as f64 / per;
    let s = format!("{v:.2}");
    s.trim_end_matches('0').trim_end_matches('.').to_owned()
}

/// The unit a saved size reads best in: the biggest that leaves at least 1.
pub fn unit_for(bytes: Option<u64>) -> usize {
    match bytes {
        Some(b) => UNITS.iter().rposition(|(_, u)| b >= *u).unwrap_or(0),
        None => 1,
    }
}

/// Whether a result passes the tab's filters (`query`: what the tab searched for).
pub fn passes(r: &SearchResult, f: &SavedFilter, query: &str) -> bool {
    let name = r.title.to_lowercase();
    let text = f.text.trim().to_lowercase();
    if !text.is_empty() && !text.split_whitespace().all(|w| name.contains(w)) {
        return false;
    }
    if f.names_only
        && !query
            .to_lowercase()
            .split_whitespace()
            .all(|w| name.contains(w))
    {
        return false;
    }
    let within = |v: Option<u64>, lo: Option<u64>, hi: Option<u64>| {
        if lo.is_none() && hi.is_none() {
            return true;
        }
        // An unknown value can't be said to be within limits.
        v.is_some_and(|v| lo.is_none_or(|lo| v >= lo) && hi.is_none_or(|hi| v <= hi))
    };
    within(
        r.seeders.map(u64::from),
        f.min_seeds.map(u64::from),
        f.max_seeds.map(u64::from),
    ) && within(r.size, f.min_size, f.max_size)
}

/// How many of the exact filters are set: the size, the seeds, the words in the name.
pub fn exact(f: &SavedFilter) -> usize {
    usize::from(f.min_size.is_some() || f.max_size.is_some())
        + usize::from(f.min_seeds.is_some() || f.max_seeds.is_some())
        + usize::from(f.names_only)
}

/// Whether any filter is set.
pub fn active(f: &SavedFilter) -> bool {
    !f.text.trim().is_empty()
        || f.names_only
        || f.min_seeds.is_some()
        || f.max_seeds.is_some()
        || f.min_size.is_some()
        || f.max_size.is_some()
}

/// A tab's label: the query, cut to `max` letters.
pub fn tab_label(query: &str, max: usize) -> String {
    let q = query.trim();
    if q.chars().count() <= max {
        q.to_owned()
    } else {
        let cut: String = q.chars().take(max.saturating_sub(1)).collect();
        format!("{}\u{2026}", cut.trim_end())
    }
}

/// The history after searching for `q`: it goes first, an older copy of it goes, and the list
/// keeps `len` queries.
pub fn remember(history: &mut Vec<String>, q: &str, len: usize) {
    let q = q.trim();
    if q.is_empty() {
        return;
    }
    history.retain(|h| !h.trim().eq_ignore_ascii_case(q));
    history.insert(0, q.to_owned());
    history.truncate(len);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(title: &str, size: Option<u64>, seeders: Option<u32>) -> SearchResult {
        SearchResult {
            title: title.into(),
            size,
            seeders,
            leechers: None,
            link: "magnet:?x".into(),
            indexer: "E".into(),
            pub_unix: None,
            info_url: None,
            plugin: None,
            info_hash: None,
        }
    }

    #[test]
    fn filters_like_qbittorrent() {
        let a = r("Ubuntu 24.04 Desktop", Some(6 << 30), Some(100));
        let b = r("Kubuntu remix", Some(700 << 20), Some(3));
        let c = r("Something else", None, None);
        let none = SavedFilter::default();
        assert!(passes(&a, &none, "ubuntu") && passes(&c, &none, "ubuntu"));
        let names = SavedFilter {
            names_only: true,
            ..Default::default()
        };
        assert!(passes(&a, &names, "Ubuntu desktop"));
        assert!(!passes(&b, &names, "ubuntu desktop"));
        assert!(!passes(&c, &names, "ubuntu"));
        let text = SavedFilter {
            text: "  KUBUNTU ".into(),
            ..Default::default()
        };
        assert!(!passes(&a, &text, "") && passes(&b, &text, ""));
        let seeds = SavedFilter {
            min_seeds: Some(5),
            max_seeds: Some(1000),
            ..Default::default()
        };
        assert!(passes(&a, &seeds, "") && !passes(&b, &seeds, "") && !passes(&c, &seeds, ""));
        let size = SavedFilter {
            min_size: parse_size("1", 2).unwrap(),
            ..Default::default()
        };
        assert!(passes(&a, &size, "") && !passes(&b, &size, ""));
        let size = SavedFilter {
            max_size: parse_size("1,5", 2).unwrap(),
            ..Default::default()
        };
        assert!(!passes(&a, &size, "") && passes(&b, &size, ""));
        assert!(active(&size) && !active(&none));
        assert_eq!((exact(&none), exact(&text), exact(&size), exact(&names)), (0, 0, 1, 1));
    }

    #[test]
    fn boxes_read_and_show_numbers() {
        assert_eq!(parse_count(" 12 "), Ok(Some(12)));
        assert_eq!(parse_count(""), Ok(None));
        assert_eq!(parse_count("-1"), Err(()));
        assert_eq!(parse_size("1.5", 2), Ok(Some(1_610_612_736)));
        assert_eq!(parse_size("700", 1), Ok(Some(700 << 20)));
        assert_eq!(parse_size("x", 1), Err(()));
        assert_eq!(parse_size("-2", 1), Err(()));
        assert_eq!(size_text(Some(1_610_612_736), 2), "1.5");
        assert_eq!(size_text(Some(700 << 20), 1), "700");
        assert_eq!(size_text(None, 1), "");
        assert_eq!(unit_for(Some(1_610_612_736)), 2);
        assert_eq!(unit_for(Some(5 << 20)), 1);
        assert_eq!(unit_for(Some(10)), 0);
        assert_eq!(unit_for(None), 1);
    }

    #[test]
    fn labels_and_history() {
        assert_eq!(tab_label(" ubuntu ", 20), "ubuntu");
        assert_eq!(
            tab_label("a very long query indeed", 10),
            "a very lo\u{2026}"
        );
        let mut h = vec!["sintel".to_owned(), "Ubuntu".to_owned(), "arch".to_owned()];
        remember(&mut h, "ubuntu", 3);
        assert_eq!(h, ["ubuntu", "sintel", "arch"]);
        remember(&mut h, "debian", 2);
        assert_eq!(h, ["debian", "ubuntu"]);
        remember(&mut h, "  ", 2);
        assert_eq!(h.len(), 2);
        remember(&mut h, "x", 0);
        assert!(h.is_empty());
        assert_eq!(
            category_labels().len(),
            bolttorrent_services::plugins::meta::CATEGORIES.len()
        );
    }
}
