//! What a person asks Settings' search (its own box and the palette's): the words apart, plain
//! wishes («не раздавать», "at night": `sayings`), and how well a row or a page answers. No window
//! code here. The letters themselves are `text_match`'s.
//!
//! People say more than a row does («ночью медленнее», «звук когда скачалось»). When no row holds
//! every word, the question is asked [`Ask::partly`]: the rows that hold most of it answer.

use std::{cmp::Reverse, ops::Range};

use crate::text_match::{self, Fit};

/// Words that say nothing alone: they need not be in a row, unless nothing else was typed.
/// So do the little words of `text_match::LITTLE`. «не» is one too, but a wish that holds it wins
/// over one that does not.
const QUIET: &[&str] = &[
    // What is to be done with a setting: every row can be changed.
    "включить", "выключить", "отключить", "отключи", "включи", "выключи", "изменить", "поменять", "сменить",
    "настроить", "настройка", "настройки", "задать", "сделать", "сделай", "поставить", "выбрать", "убрать",
    "запретить", "разрешить", "не",
    "enable", "disable", "turn", "change", "set", "choose", "make", "setting", "settings", "stop", "dont", "don't",
    "not", "no", "on", "off",
];

/// One typed word.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Word {
    text: String,
    /// It may be missing from the answer (`QUIET`, a number).
    quiet: bool,
}

/// What was typed, ready to be compared with rows.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Ask {
    words: Vec<Word>,
    /// One wrong letter is forgiven.
    typos: bool,
    /// No row holds every word: how much of them one must hold (`partly`).
    part: Option<Part>,
}

/// How much of a question a row holds, the better ones greater.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
struct Share {
    /// Its words found where the row says what it is about, not in a hint.
    called: usize,
    /// Whether one of its wishes was typed whole.
    wish: bool,
    /// All its words that the row says.
    words: usize,
    /// How many rows say the rarest of the words found.
    rare: Reverse<usize>,
}

/// What the best rows hold of a question that no row holds whole.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Part {
    /// How many rows say each word.
    rows: Vec<usize>,
    best: Share,
}

/// What a row says for itself, and what stands over it.
#[derive(Clone, Copy, Debug, Default)]
pub struct Said<'a> {
    pub title: &'a str,
    pub keywords: &'a str,
    pub hint: &'a str,
    /// The words people use for it (`sayings::of`), wishes apart by `|`.
    pub wishes: &'a str,
    pub group: &'a str,
    pub about: &'a str,
    pub section: &'a str,
}

/// How well the places answer. A wish said in full wins over a title that only has the word.
const WISH: u16 = 110;
/// A wish said in full, and more than it.
const WISH_AND_MORE: u16 = 105;
const TITLE: u16 = 100;
/// The words of a wish without the quiet ones.
const WISH_PART: u16 = 90;
const KEYWORD: u16 = 60;
const GROUP: u16 = 45;
const SECTION: u16 = 40;
const ABOUT: u16 = 35;
const HINT: u16 = 30;

/// From here on a row is about what was asked; below it only mentions it.
pub const ABOUT_IT: u16 = 50;

/// What a weaker fit of the letters takes away.
fn less(points: u16, fit: Fit) -> u16 {
    points
        - points
            * match fit {
                Fit::Whole => 0,
                Fit::Start => 4,
                Fit::Stem => 8,
                Fit::Typo => 25,
            }
            / 100
}

impl Ask {
    /// The words of `q`, each in the letters searches compare.
    pub fn new(q: &str) -> Ask {
        let trimmed = |w: &str| {
            let w = w.trim_matches(|c: char| "«»\"“”()?!,;:*".contains(c)).trim_end_matches('.');
            // ".txt" is looked for as «txt»; ".!qb" keeps its sign.
            let bare = w.trim_start_matches('.');
            let w = if bare.starts_with(char::is_alphanumeric) { bare } else { w };
            w.chars().map(text_match::fold).collect::<String>()
        };
        let mut words: Vec<Word> = q
            .split_whitespace()
            .map(trimmed)
            .filter(|w| !w.is_empty())
            .map(|text| Word {
                quiet: text_match::little(&text)
                    || QUIET.contains(&text.as_str())
                    || text.chars().all(|c| c.is_ascii_digit() || ".,:%×x".contains(c)),
                text,
            })
            .collect();
        if words.iter().all(|w| w.quiet) {
            for w in &mut words {
                w.quiet = false;
            }
        }
        Ask { words, typos: false, part: None }
    }

    pub fn is_empty(&self) -> bool {
        self.words.is_empty()
    }

    /// The words as they are compared, for what the search says it looked for.
    pub fn text(&self) -> String {
        let words: Vec<&str> = self.words.iter().map(|w| w.text.as_str()).collect();
        words.join(" ")
    }

    /// The same question with one wrong letter a word forgiven.
    pub fn forgiving(mut self) -> Ask {
        self.typos = true;
        self
    }

    /// What `q` may have meant when nothing answers it as it is: the keys of the other layout,
    /// then a wrong letter in either.
    pub fn others(q: &str) -> Vec<Ask> {
        let turned = text_match::other_layout(q).map(|t| Ask::new(&t));
        let mut out: Vec<Ask> = turned.clone().into_iter().collect();
        out.push(Ask::new(q).forgiving());
        out.extend(turned.map(Ask::forgiving));
        out
    }

    /// The same question where no row holds all of its words: the rows that hold most of them
    /// answer, and of those the ones with the rarest («ночью» says more than «скорость»). `each`
    /// goes over what every row says, twice. None: no row holds any.
    pub fn partly(mut self, each: impl Fn(&mut dyn FnMut(&Said))) -> Option<Ask> {
        if self.words.iter().filter(|w| !w.quiet).count() < 2 {
            return None;
        }
        let mut rows = vec![0; self.words.len()];
        each(&mut |said| {
            for (n, w) in rows.iter_mut().zip(&self.words) {
                *n += usize::from(!w.quiet && self.place(w, said).is_some());
            }
        });
        let mut best = Share::default();
        each(&mut |said| best = best.max(self.share(said, &rows).0));
        self.part = (best.words > 0).then_some(Part { rows, best });
        self.part.is_some().then_some(self)
    }

    /// Whether only a part of it is answered.
    pub fn is_part(&self) -> bool {
        self.part.is_some()
    }

    /// How well `said` answers: every word that is not quiet must be somewhere in it. None: not
    /// at all.
    pub fn score(&self, said: &Said) -> Option<u16> {
        if self.is_empty() {
            return None;
        }
        if let Some(part) = &self.part {
            let (share, points) = self.share(said, &part.rows);
            // As much of it as the best ones; the rarest word they say, or a wish typed whole.
            let rarest = share.rare >= part.best.rare;
            let as_much = (share.called, share.words) == (part.best.called, part.best.words);
            return (as_much && (rarest || share.wish)).then_some(points + if rarest { 3 } else { 0 });
        }
        // «Куда качать» with a word more, which the row need not say.
        let said_so = self.whole_wish(said.wishes).filter(|n| *n > 1).map(|_| WISH_AND_MORE);
        self.wish(said.wishes).max(self.said_apart(said)).max(said_so)
    }

    /// How long the longest wish is that was typed whole, whatever else was typed. None: no wish,
    /// or only quiet words of one.
    fn whole_wish(&self, wishes: &str) -> Option<usize> {
        let typed = |x: &str| self.words.iter().find(|w| text_match::fit(x, &w.text, self.typos).is_some());
        let whole = |wish: &str| {
            let of: Option<Vec<&Word>> = wish.split_whitespace().map(typed).collect();
            of.filter(|of| of.iter().any(|w| !w.quiet)).map(|of| of.len())
        };
        wishes.split('|').filter_map(whole).max()
    }

    /// The best place of one word: where the row says it, or in what people call the row.
    fn place(&self, w: &Word, said: &Said) -> Option<u16> {
        let wished = text_match::fit(said.wishes, &w.text, self.typos).map(|(f, _)| less(WISH_PART, f));
        self.said_at(w, said).max(wished)
    }

    /// How much of the question `said` holds, and how well (as `score` counts).
    fn share(&self, said: &Said, rows: &[usize]) -> (Share, u16) {
        let mut out = Share { rare: Reverse(usize::MAX), ..Share::default() };
        let (mut sum, mut n) = (0, 0);
        for (w, rows) in self.words.iter().zip(rows).filter(|(w, _)| !w.quiet) {
            let Some(points) = self.place(w, said) else { continue };
            (sum, n) = (sum + points, n + 1);
            out.called += usize::from(points >= ABOUT_IT);
            out.rare = out.rare.max(Reverse(*rows));
        }
        if n == 0 {
            return (Share::default(), 0);
        }
        out.words = usize::from(n);
        out.wish = self.whole_wish(said.wishes).is_some();
        (out, if out.wish { WISH_AND_MORE.max(sum / n) } else { sum / n })
    }

    /// The best wish of `wishes` that holds what was typed; a longer wish than was asked for is a
    /// little further off.
    fn wish(&self, wishes: &str) -> Option<u16> {
        if wishes.is_empty() {
            return None;
        }
        let in_it = |wish: &str, w: &Word| text_match::fit(wish, &w.text, self.typos).map(|(f, _)| f);
        wishes
            .split('|')
            .filter_map(|wish| {
                let loud = self.words.iter().filter(|w| !w.quiet);
                let worst = loud.map(|w| in_it(wish, w)).min()??;
                let all = self.words.iter().all(|w| in_it(wish, w).is_some());
                let more = wish.split_whitespace().count().saturating_sub(self.words.len());
                let points = if all { WISH } else { WISH_PART };
                Some(less(points, worst) - 2 * more.min(5) as u16)
            })
            .max()
    }

    /// The best place of one word among those the row itself says.
    fn said_at(&self, w: &Word, said: &Said) -> Option<u16> {
        let places = [
            (said.title, TITLE),
            (said.keywords, KEYWORD),
            (said.group, GROUP),
            (said.section, SECTION),
            (said.about, ABOUT),
            (said.hint, HINT),
        ];
        let at = |&(text, points): &(&str, u16)| {
            text_match::fit(text, &w.text, self.typos).map(|(f, _)| less(points, f))
        };
        places.iter().filter_map(at).max()
    }

    /// Each word at its best place, together as far as the words are on average.
    fn said_apart(&self, said: &Said) -> Option<u16> {
        let (mut sum, mut n) = (0, 0);
        for w in self.words.iter().filter(|w| !w.quiet) {
            sum += self.said_at(w, said)?;
            n += 1;
        }
        // The title that begins with the word is called so; one that only has it is not.
        let first = self.words.iter().find(|w| !w.quiet)?;
        let called = text_match::fit(said.title, &first.text, self.typos).is_some_and(|(_, r)| r.start == 0);
        Some(sum / n + if called { 3 } else { 0 })
    }

    /// Where the words stand in `text`, to be marked: apart, from left to right.
    pub fn marks(&self, text: &str) -> Vec<Range<usize>> {
        let mut out: Vec<Range<usize>> = Vec::new();
        for w in self.words.iter().filter(|w| !w.quiet) {
            if let Some((_, r)) = text_match::fit(text, &w.text, self.typos)
                && out.iter().all(|o| r.end <= o.start || r.start >= o.end)
            {
                out.push(r);
            }
        }
        out.sort_by_key(|r| r.start);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn said<'a>(title: &'a str, wishes: &'a str) -> Said<'a> {
        Said { title, wishes, ..Said::default() }
    }

    fn points(q: &str, s: Said) -> Option<u16> {
        Ask::new(q).score(&s)
    }

    #[test]
    fn a_wish_said_in_full_wins_over_the_word_in_a_title() {
        let ratio = said("Раздавать до рейтинга", "не раздавать|stop seeding");
        let many = said("Раздавать одновременно", "");
        assert!(points("не раздавать", ratio) > points("не раздавать", many));
        assert!(points("раздавать", many) > Some(ABOUT_IT));
        assert_eq!(points("не раздавать", said("Папка загрузок", "сменить папку")), None);
        // Quiet words may be missing, loud ones may not.
        assert!(points("как изменить рейтинг", ratio).is_some());
        assert_eq!(points("рейтинг папки", ratio), None);
        assert!(points("рейтинг 1.5", ratio).is_some(), "a number is not asked of the row");
    }

    #[test]
    fn words_are_looked_for_apart_and_the_better_place_counts() {
        let s = Said {
            title: "Порт для входящих",
            keywords: "forward проброс",
            hint: "Меняется на роутере",
            ..Said::default()
        };
        assert!(points("порт роутер", s).is_some());
        assert!(points("порт", s) > points("проброс", s));
        assert!(points("проброс", s) > points("роутер", s));
        assert!(points("порт", s) > points("порт", said("Открывать порт", "")), "called so first");
        assert_eq!(points("", s), None);
        assert_eq!(points("  «»", s), None);
    }

    #[test]
    fn signs_around_a_word_are_not_part_of_it() {
        let masks = said("Какие файлы пропускать", "txt|не качать txt");
        for q in ["txt", ".txt", "*.txt", "«txt»", "TXT?"] {
            assert!(points(q, masks).is_some(), "{q}");
        }
        assert!(points(".!qb", said("Окончание .!qB", "")).is_some());
    }

    #[test]
    fn only_quiet_words_are_looked_for_as_they_are() {
        assert!(points("включить", said("Включить веб-интерфейс", "")).is_some());
        assert_eq!(points("включить", said("Анимация", "")), None);
        assert!(points("8080", said("Порт 8080", "")).is_some());
    }

    #[test]
    fn the_other_keys_come_before_a_wrong_letter() {
        let port = said("Порт для входящих", "");
        let others = Ask::others("gjhn");
        assert_eq!(others[0].text(), "порт");
        assert!(others[0].score(&port).is_some());
        assert_eq!(Ask::new("gjhn").score(&port), None);
        let speed = said("Скорость", "");
        assert_eq!(Ask::new("скрость").score(&speed), None);
        assert!(Ask::others("скрость").iter().any(|a| a.score(&speed).is_some()));
        // The other keys and a wrong letter together: «crhjcnm» is «скрость».
        assert!(Ask::others("crhjcnm").iter().any(|a| a.score(&speed).is_some()));
    }

    /// What rows answer `q`, or a part of it when none holds it all, the best first.
    fn part(q: &str, rows: &[Said]) -> Vec<String> {
        let ask = Ask::new(q);
        let whole = rows.iter().any(|r| ask.score(r).is_some());
        let part = |ask: Ask| ask.partly(|see| rows.iter().for_each(see));
        let Some(ask) = (if whole { Some(ask) } else { part(ask) }) else { return Vec::new() };
        let mut out: Vec<_> = rows.iter().filter_map(|r| Some((ask.score(r)?, r.title))).collect();
        out.sort_by_key(|(s, _)| Reverse(*s));
        out.into_iter().map(|(_, t)| t.to_owned()).collect()
    }

    #[test]
    fn a_word_too_many_leaves_the_rows_that_hold_the_rest() {
        let rows = [
            Said { section: "Скорость", ..said("Скорость загрузки", "скорость") },
            Said { section: "Скорость", ..said("Расписание", "ночью|днем медленнее|at night") },
            said("Уведомлять, когда скачано", ""),
            said("Скачанное в папке", "куда качать"),
            said("Со звуком", "звук"),
            said("Раздавать до рейтинга", "не раздавать"),
            said("Раздавать одновременно", ""),
        ];
        assert_eq!(part("ночью медленнее", &rows), ["Расписание"], "words of two wishes");
        assert_eq!(part("скорость ночью", &rows), ["Расписание"], "a word of it, and its section");
        assert_eq!(part("звук когда скачалось", &rows)[0], "Со звуком", "a wish of one word");
        assert_eq!(part("куда качать фильмы", &rows), ["Скачанное в папке"]);
        assert_eq!(part("не раздавать после скачивания", &rows)[0], "Раздавать до рейтинга");
        assert_eq!(part("звук раздавать", &rows), ["Со звуком"], "the rarer word");
        assert!(part("синий трактор", &rows).is_empty());
        assert!(part("трактор", &rows).is_empty() && part("", &rows).is_empty());
    }

    #[test]
    fn every_word_is_marked_once() {
        let at = |q: &str, t: &str| -> Vec<String> {
            Ask::new(q).marks(t).into_iter().map(|r| t[r].to_owned()).collect()
        };
        assert_eq!(at("порт роутер", "Открывать порт на роутере"), ["порт", "роутер"]);
        assert_eq!(at("раздавать", "Раздача после загрузки"), ["Раздача"]);
        assert_eq!(at("порт порт", "Порт"), ["Порт"]);
        assert!(at("не", "не спать").len() == 1);
    }
}
