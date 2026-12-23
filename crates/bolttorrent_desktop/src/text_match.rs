//! What was typed into a search against the words of a text, for every search of the window (the
//! rows of Settings, the palette's commands, the names of torrents): letters in any case, «е» for
//! «ё», words matched from their start, other endings of the same word, one wrong letter, and the
//! keys of the other layout (`gjhn` is «порт»). Nothing here knows of a window; nothing allocates
//! per text but what [`other_layout`] returns.

use std::ops::Range;

/// A letter as searches compare it: small, «ё» as «е», a no-break space as a space.
pub fn fold(c: char) -> char {
    match c {
        'ё' | 'Ё' => 'е',
        '\u{a0}' | '\u{202f}' => ' ',
        c if c.is_ascii() => c.to_ascii_lowercase(),
        // The two alphabets most is typed in, without the tables of all the others.
        'а'..='я' => c,
        'А'..='Я' => char::from_u32(c as u32 + 0x20).unwrap_or(c),
        c => c.to_lowercase().next().unwrap_or(c),
    }
}

/// Words that say nothing of what is looked for: «когда», «на», "the". A search does without them.
/// «не» and "not" are not here: they turn the meaning round.
const LITTLE: &[&str] = &[
    "как", "где", "что", "мне", "мой", "моя", "мои", "свой", "бы", "и", "а", "в", "во", "на", "с", "со", "по", "к",
    "ко", "о", "от", "до", "из", "за", "для", "при", "под", "про", "или", "у", "сам", "сама", "сами", "само", "нужно",
    "надо", "можно", "хочу", "чтобы", "чтоб", "когда", "после", "потом", "пока", "перед", "если", "чем", "уже", "это",
    "так", "почему", "зачем", "слишком", "очень", "был", "была", "было", "были",
    "how", "where", "what", "do", "does", "can", "is", "it", "the", "a", "an", "my", "i", "to", "of", "in", "at",
    "for", "with", "from", "when", "and", "or", "after", "before", "while", "if", "then", "are", "be", "this", "that",
    "so", "too", "very", "why", "me", "until", "once", "want", "need",
];

/// Whether a word (small letters) is one of those a search does without.
pub fn little(word: &str) -> bool {
    LITTLE.contains(&word)
}

/// How well a word of a text answers a typed word, the best last.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Fit {
    /// One letter is wrong, missing, too many or out of its turn.
    Typo,
    /// Another ending of the same word: «раздавать» and «раздача».
    Stem,
    /// The text's word begins with it: «пир» and «пирам».
    Start,
    Whole,
}

/// The words of `text` (letters and figures in a row) with their places.
fn words(text: &str) -> impl Iterator<Item = Range<usize>> + '_ {
    let mut chars = text.char_indices().peekable();
    std::iter::from_fn(move || {
        let start = loop {
            let (i, c) = chars.next()?;
            if c.is_alphanumeric() {
                break i;
            }
        };
        let mut end = text.len();
        while let Some(&(i, c)) = chars.peek() {
            if !c.is_alphanumeric() {
                end = i;
                break;
            }
            chars.next();
        }
        Some(start..end)
    })
}

/// Where `q` starts a word of `text`, in any case: «пир» finds «Пиров» and «пирам», not
/// «Копировать»; «е» finds «ё». What starts with a sign (".!qb") or holds spaces is looked for
/// as it is, a sign anywhere. The byte range in `text`.
pub fn word_at(text: &str, q: &str) -> Option<Range<usize>> {
    let first = q.chars().next()?;
    let anywhere = !first.is_alphanumeric();
    let mut before = ' ';
    for (i, c) in text.char_indices() {
        if anywhere || !before.is_alphanumeric() {
            let mut rest = text[i..].char_indices();
            let mut end = i;
            let all = q.chars().all(|qc| {
                rest.next().is_some_and(|(at, tc)| {
                    end = i + at + tc.len_utf8();
                    fold(tc) == fold(qc)
                })
            });
            if all {
                return Some(i..end);
            }
        }
        before = c;
    }
    None
}

/// How well `text` answers the typed word `q`, and where: its best word. With `typos` a word one
/// letter off answers too.
pub fn fit(text: &str, q: &str, typos: bool) -> Option<(Fit, Range<usize>)> {
    if let Some(at) = word_at(text, q) {
        let whole = !text[at.end..].chars().next().is_some_and(char::is_alphanumeric);
        // The word itself further on answers better than one that only begins with it.
        let itself = || words(text).find(|w| same(&text[w.clone()], q));
        return match whole {
            true => Some((Fit::Whole, at)),
            false => Some(itself().map_or((Fit::Start, at), |w| (Fit::Whole, w))),
        };
    }
    if !q.chars().all(char::is_alphabetic) {
        return None;
    }
    // Both kinds below begin with the same letter: most words are done with at a glance.
    let first = q.chars().next().map(fold);
    let alike = || words(text).filter(|w| text[w.clone()].chars().next().map(fold) == first);
    if let Some(w) = alike().find(|w| same_stem(&text[w.clone()], q)) {
        return Some((Fit::Stem, w));
    }
    let near = |w: &Range<usize>| one_off_start(&text[w.clone()], q);
    typos.then(|| alike().find(near)).flatten().map(|w| (Fit::Typo, w))
}

fn same(a: &str, b: &str) -> bool {
    a.chars().map(fold).eq(b.chars().map(fold))
}

/// Two forms of one word: most of the shorter one is the same, and what follows is no longer than
/// an ending. «сеть» and «сети» are told by three letters of four.
fn same_stem(a: &str, b: &str) -> bool {
    let (la, lb) = (a.chars().count(), b.chars().count());
    let same = a.chars().map(fold).zip(b.chars().map(fold)).take_while(|(x, y)| x == y).count();
    if (la, lb) == (4, 4) {
        return same == 3;
    }
    same >= 4 && la - same <= 4 && lb - same <= 4 && same * 10 >= la.min(lb) * 6
}

/// Whether `word`, or its beginning while `q` is not typed to its end, is `q` with one letter
/// wrong, missing, too many, or two neighbours in each other's place. Words of four letters and
/// more: a shorter one is one letter off too many others.
fn one_off_start(word: &str, q: &str) -> bool {
    let n = q.chars().count();
    if n < 4 {
        return false;
    }
    let len = word.chars().count();
    if len + 1 < n {
        return false;
    }
    // Only the beginning of a word that is longer than what was typed.
    let begins = if n >= 5 && len > n + 1 { (n - 1)..=(n + 1) } else { len..=len };
    begins.into_iter().any(|l| one_off(word.chars().take(l), l, q.chars(), n))
}

/// `a` (`la` letters) and `b` (`lb`) differ by one letter, or by two neighbours that changed
/// places. The same word is not one letter off.
fn one_off(
    a: impl Iterator<Item = char> + Clone,
    la: usize,
    b: impl Iterator<Item = char> + Clone,
    lb: usize,
) -> bool {
    if la.abs_diff(lb) > 1 {
        return false;
    }
    let (a, b) = (a.map(fold), b.map(fold));
    let same = a.clone().zip(b.clone()).take_while(|(x, y)| x == y).count();
    // The first letter is seldom the wrong one, and without it too much is alike.
    if same == 0 {
        return false;
    }
    let (mut x, mut y) = (a.skip(same), b.skip(same));
    if la < lb {
        y.next();
    } else if la > lb {
        x.next();
    } else {
        let (x0, y0) = (x.next(), y.next());
        if x0.is_none() {
            return false;
        }
        let (x1, y1) = (x.next(), y.next());
        let swapped = x1.is_some() && x0 == y1 && x1 == y0;
        if !swapped && x1 != y1 {
            return false;
        }
    }
    x.eq(y)
}

/// The keys of a Latin keyboard and what a Russian one has on them.
const KEYS: [(&str, &str); 2] = [
    ("qwertyuiop[]asdfghjkl;'zxcvbnm,.`", "йцукенгшщзхъфывапролджэячсмитьбюё"),
    ("QWERTYUIOP{}ASDFGHJKL:\"ZXCVBNM<>~", "ЙЦУКЕНГШЩЗХЪФЫВАПРОЛДЖЭЯЧСМИТЬБЮЁ"),
];

/// The same keys pressed in the other layout: «gjhn» is «порт», «зщке» is "port". None when
/// there is nothing to turn, or when `text` already has letters of both.
pub fn other_layout(text: &str) -> Option<String> {
    let latin = text.chars().any(|c| c.is_ascii_alphabetic());
    let russian = text.chars().any(|c| matches!(c, 'а'..='я' | 'А'..='Я' | 'ё' | 'Ё'));
    if latin == russian {
        return None;
    }
    let turn = |c: char| {
        KEYS.iter()
            .find_map(|(en, ru)| {
                let (from, to) = if latin { (en, ru) } else { (ru, en) };
                from.chars().zip(to.chars()).find(|(k, _)| *k == c).map(|(_, v)| v)
            })
            .unwrap_or(c)
    };
    Some(text.chars().map(turn).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn how(text: &str, q: &str) -> Option<Fit> {
        fit(text, q, true).map(|(f, _)| f)
    }

    #[test]
    fn letters_are_compared_small() {
        for (c, want) in [('Я', 'я'), ('А', 'а'), ('Ё', 'е'), ('Q', 'q'), ('É', 'é'), ('Ї', 'ї'), ('7', '7')] {
            assert_eq!(fold(c), want);
        }
    }

    #[test]
    fn a_word_is_found_from_its_start_in_any_case() {
        assert_eq!(word_at("Пиров всего", "пир"), Some(0..6));
        assert_eq!(word_at("Копировать", "пир"), None);
        assert_eq!(word_at("Светлая или тёмная", "темная").map(|r| r.start), Some("Светлая или ".len()));
        assert_eq!(word_at("имя.!qB", ".!qb").map(|r| r.start), Some("имя".len()), "a sign anywhere");
        assert_eq!(word_at("Порт\u{a0}роутера", "порт роут").map(|r| r.start), Some(0));
        assert_eq!(word_at("Порт", ""), None);
        assert_eq!(word_at("", "п"), None);
    }

    #[test]
    fn the_word_itself_beats_its_beginning_an_ending_and_a_typo() {
        assert_eq!(how("Порт для входящих", "порт"), Some(Fit::Whole));
        assert_eq!(how("Портативный порт", "порт"), Some(Fit::Whole));
        assert_eq!(how("Пиров всего", "пир"), Some(Fit::Start));
        assert_eq!(how("Раздача после загрузки", "раздавать"), Some(Fit::Stem));
        assert_eq!(how("Папка загрузок", "загрузка"), Some(Fit::Stem));
        assert_eq!(how("Сеть", "сети"), Some(Fit::Stem));
        assert_eq!(how("Crash reports while seeding", "seeds"), Some(Fit::Stem));
        assert_eq!(how("Перенос", "переход"), None, "only the prefix of a word is shared");
        assert_eq!(how("Перепроверка", "перенос"), None);
        assert!(Fit::Whole > Fit::Start && Fit::Start > Fit::Stem && Fit::Stem > Fit::Typo);
    }

    #[test]
    fn one_letter_may_be_wrong_in_a_word_of_four_or_more() {
        for q in ["скрость", "скорсть", "скоорсть", "скорлсть"] {
            assert_eq!(how("Скорость", q), Some(Fit::Typo), "{q}");
        }
        // A letter too many near the end reads as another ending.
        for q in ["скоростт", "скороость"] {
            assert_eq!(how("Скорость", q), Some(Fit::Stem), "{q}");
        }
        assert_eq!(how("Уведомления Windows", "уведмления"), Some(Fit::Typo));
        assert_eq!(how("Уведомления", "уведмле"), Some(Fit::Typo), "not typed to the end yet");
        assert_eq!(how("Скорость", "скрсть"), None, "two letters");
        assert_eq!(how("Порт", "поэт"), Some(Fit::Typo));
        assert_eq!(how("Сон", "сан"), None, "too short to guess");
        assert_eq!(fit("Скорость", "скрость", false), None, "only where it is asked for");
        assert_eq!(how("8081", "8080"), None, "a number is what it is");
    }

    #[test]
    fn the_keys_of_the_other_layout() {
        assert_eq!(other_layout("gjhn").as_deref(), Some("порт"));
        assert_eq!(other_layout("зщке").as_deref(), Some("port"));
        assert_eq!(other_layout("Ntvyfz ntvf").as_deref(), Some("Темная тема"));
        assert_eq!(other_layout(",fpf").as_deref(), Some("база"));
        assert_eq!(other_layout("порт upnp"), None, "both are there");
        assert_eq!(other_layout("8080"), None);
        for (en, ru) in KEYS {
            assert_eq!(en.chars().count(), ru.chars().count());
        }
    }
}
