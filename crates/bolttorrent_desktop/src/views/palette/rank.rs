//! How well a line of the palette answers what was typed. Every word typed must be found in it;
//! its name counts for more than what it is also known by (`keywords`, in both languages), a
//! word itself for more than its beginning, another ending or a word one letter off. A command
//! does without the little words («как добавить торрент»), and when nothing holds every word,
//! the lines that hold most of them answer ([`Typed::part`]).

use crate::text_match::{Fit, fit, fold, little, other_layout, word_at};

/// What was typed, in one way of reading it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Typed {
    words: Vec<String>,
    /// One wrong letter is forgiven.
    typos: bool,
}

/// The ways to read `q`, the likeliest first: as it stands, as the same keys of the other layout,
/// and both with one wrong letter. The first one that anything answers is the right one.
pub fn readings(q: &str) -> Vec<Typed> {
    let split = |q: &str| q.split_whitespace().map(str::to_owned).collect::<Vec<_>>();
    let mut asks = vec![split(q)];
    asks.extend(other_layout(q).map(|q| split(&q)));
    asks.retain(|words| !words.is_empty());
    let mut out: Vec<Typed> = Vec::new();
    for typos in [false, true] {
        out.extend(asks.iter().map(|w| Typed { words: w.clone(), typos }));
    }
    out
}

impl Typed {
    /// The words as they were read.
    pub fn text(&self) -> String {
        self.words.join(" ")
    }

    pub fn forgives(&self) -> bool {
        self.typos
    }

    /// How well one word is answered.
    fn word(&self, w: &str, title: &str, keywords: &str) -> Option<u32> {
        let named = fit(title, w, self.typos).map(|(how, at)| {
            let first = if at.start == 0 { 5 } else { 0 };
            first
                + match how {
                    Fit::Whole => 100,
                    Fit::Start => 90,
                    Fit::Stem => 70,
                    Fit::Typo => 45,
                }
        });
        let known = || {
            fit(keywords, w, self.typos).map(|(how, _)| match how {
                Fit::Whole => 60,
                Fit::Start => 52,
                Fit::Stem => 40,
                Fit::Typo => 20,
            })
        };
        named.max(known())
    }

    /// 0 to 125, None when a word is in neither.
    pub fn score(&self, title: &str, keywords: &str) -> Option<u32> {
        let mut sum = 0;
        for w in &self.words {
            sum += self.word(w, title, keywords)?;
        }
        let n = u32::try_from(self.words.len()).unwrap_or(u32::MAX).max(1);
        // Called just so: «Настройки», "RSS".
        let whole = word_at(title, &self.words.join(" ")).is_some_and(|r| r == (0..title.len()));
        Some(sum / n + if whole { 20 } else { 0 })
    }

    /// The words that say something; all of them when none does.
    fn loud(&self) -> Vec<&String> {
        let says = |w: &&String| !little(&w.chars().map(fold).collect::<String>());
        let loud: Vec<&String> = self.words.iter().filter(says).collect();
        if loud.is_empty() { self.words.iter().collect() } else { loud }
    }

    /// `score` for a command: the little words may be missing from it.
    pub fn command(&self, title: &str, keywords: &str) -> Option<u32> {
        self.score(title, keywords).or_else(|| {
            let loud = self.loud();
            let sum: Option<u32> = loud.iter().map(|w| self.word(w, title, keywords)).sum();
            Some(sum? / u32::try_from(loud.len()).unwrap_or(u32::MAX)).map(|s| s.saturating_sub(5))
        })
    }

    /// How many of several words are in the line, and how well: when nothing holds them all, the
    /// lines that hold the most answer.
    pub fn part(&self, title: &str, keywords: &str) -> Option<(usize, u32)> {
        let loud = self.loud();
        let points: Vec<u32> = loud.iter().filter_map(|w| self.word(w, title, keywords)).collect();
        let n = u32::try_from(points.len()).ok().filter(|n| *n > 0 && loud.len() > 1)?;
        Some((points.len(), (points.iter().sum::<u32>() / n).saturating_sub(20)))
    }

    /// A name is often glued of words ("BigBuckBunny.mkv"): a part of it will do when nothing
    /// starts so.
    pub fn inside(&self, name: &str) -> bool {
        let name = name.to_lowercase();
        self.words.iter().all(|w| w.chars().count() >= 3 && name.contains(&w.to_lowercase()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The titles that answer, the best first; `|` parts a title from its keywords.
    fn find(q: &str, of: &[&'static str]) -> Vec<&'static str> {
        for typed in readings(q) {
            let mut out: Vec<(u32, &str)> = of
                .iter()
                .filter_map(|x| {
                    let (title, kw) = x.split_once('|').unwrap_or((x, ""));
                    Some((typed.score(title, kw)?, title))
                })
                .collect();
            out.sort_by_key(|(s, _)| std::cmp::Reverse(*s));
            if !out.is_empty() {
                return out.into_iter().map(|(_, t)| t).collect();
            }
        }
        Vec::new()
    }

    const SOME: &[&str] = &[
        "Поставить всё на паузу|pause stop all пауза остановить",
        "Возобновить всё|resume start all продолжить",
        "Открыть настройки|settings preferences options параметры",
        "Настройки торрента|",
        "Добавить торрент или magnet-ссылку…|add torrent file open",
        "Скорость загрузки|",
        "Здоровье Эфира|health port порт",
        "Порт для входящих|",
    ];

    #[test]
    fn the_name_comes_before_what_it_is_also_known_by() {
        assert_eq!(find("порт", SOME), ["Порт для входящих", "Здоровье Эфира"]);
        assert_eq!(find("настройки", SOME)[0], "Настройки торрента", "its first word");
        assert_eq!(find("открыть настр", SOME), ["Открыть настройки"], "every word counts");
        assert!(find("настройки сети", SOME).is_empty());
        let named = ["RSS", "Открыть RSS-ленты"];
        assert_eq!(find("rss", &named)[0], "RSS", "called just so");
    }

    #[test]
    fn both_languages_either_layout_and_one_wrong_letter() {
        assert_eq!(find("pause", SOME), ["Поставить всё на паузу"]);
        assert_eq!(find("все", SOME).len(), 2, "«е» for «ё»");
        assert_eq!(find("gfepf", SOME), ["Поставить всё на паузу"], "«пауза» in the other layout");
        assert_eq!(find("зфгыу", SOME), ["Поставить всё на паузу"], "\"pause\" too");
        assert_eq!(find("скрость", SOME), ["Скорость загрузки"]);
        assert_eq!(find("пуаза", SOME), ["Поставить всё на паузу"]);
        // What is right as typed is not read any other way.
        assert!(!readings("порт")[0].forgives());
        assert!(find("ффффф", SOME).is_empty() && readings("  ").is_empty());
    }

    #[test]
    fn little_words_and_a_word_too_many_leave_a_command() {
        let how = |q: &str, title: &str| readings(q)[0].command(title, "");
        assert!(how("как добавить торрент", "Добавить торрент или ссылку…").is_some());
        assert!(how("добавить торрент", "Добавить торрент") > how("как добавить торрент", "Добавить торрент"));
        assert_eq!(how("не добавить", "Добавить торрент"), None, "«не» is not a little word");
        assert_eq!(how("как", "Добавить торрент"), None);
        let part = |q: &str, title: &str| readings(q)[0].part(title, "").map(|(n, _)| n);
        assert_eq!(part("поделиться фильмом с другом", "Поделиться папкой или файлом…"), Some(1));
        assert_eq!(part("папкой поделиться быстро", "Поделиться папкой или файлом…"), Some(2));
        assert_eq!(part("поделиться", "Поделиться папкой"), None, "one word is not a part");
        assert_eq!(part("синий трактор", "Поделиться папкой"), None);
    }

    #[test]
    fn a_glued_name_is_found_by_a_part_of_it() {
        let typed = &readings("buck bunny")[0];
        assert!(typed.inside("BigBuckBunny.1080p.mkv") && !typed.inside("BigBuck.mkv"));
        assert!(!readings("mk")[0].inside("BigBuck.mkv"), "too little to go by");
    }
}
