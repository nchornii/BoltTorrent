//! How a language writes its numbers and parts its sentences. A translation file says it with examples, as texts like all
//! the others: "1.5" is translated as "1,5".

use crate::{L, Lang, lang};

/// What stands between a number's whole part and its decimals.
pub fn decimal_mark() -> &'static str {
    // translators: How your language writes one and a half. Every number with decimals takes this mark.
    between(L("1.5", "1,5"), '1', '5', ".")
}

/// What stands between the thousands of a big number.
pub fn thousands_mark() -> &'static str {
    // translators: How your language writes one thousand. Use a no-break space if it is a space.
    let said = L("1,000", "1\u{a0}000");
    said.strip_prefix('1').and_then(|s| s.strip_suffix("000")).unwrap_or(",")
}

/// The percent sign with what stands before it.
pub fn percent_sign() -> &'static str {
    // translators: How your language writes fifty percent. Use a no-break space if there is a space.
    let said = L("50%", "50\u{a0}%");
    said.strip_prefix("50").filter(|s| s.contains(['%', '٪'])).unwrap_or("%")
}

/// What stands between the things of a list, and between the halves of a sentence.
pub fn comma() -> &'static str {
    // translators: How your language parts the things of a list, shown with two numbers: "1, 2". Chinese writes "1，2".
    between(L("1, 2", "1, 2"), '1', '2', ", ")
}

/// What stands between a sentence and the one after it.
pub fn stop() -> &'static str {
    // translators: How your language ends a sentence before the next one, shown with two numbers: "1. 2". Chinese writes "1。2".
    between(L("1. 2", "1. 2"), '1', '2', ". ")
}

/// What stands between a word and what is said of it.
pub fn colon() -> &'static str {
    // translators: How your language writes a colon and what follows, shown with two numbers: "1: 2". Chinese writes "1：2".
    between(L("1: 2", "1: 2"), '1', '2', ": ")
}

fn between(said: &'static str, first: char, last: char, or: &'static str) -> &'static str {
    let mark = said.strip_prefix(first).and_then(|s| s.strip_suffix(last));
    mark.filter(|m| !m.is_empty() && !m.contains(char::is_alphanumeric)).unwrap_or(or)
}

/// A number as Rust writes it ("1.5"), with the language's decimal mark.
pub fn decimal(number: String) -> String {
    match lang() {
        Lang::En => number,
        _ => number.replace('.', decimal_mark()),
    }
}

/// A whole number with its thousands apart: "1,063", "1 063".
pub fn grouped(n: u64) -> String {
    let digits = n.to_string();
    let mark = thousands_mark();
    let mut out = String::with_capacity(digits.len() + 8);
    for (i, d) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push_str(mark);
        }
        out.push(d);
    }
    out
}
