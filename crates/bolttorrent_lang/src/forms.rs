//! How many plural forms a language has and which one a number takes: the `Plural-Forms` line of a
//! translation file, an expression in C over `n`
//! (`nplurals=3; plural=(n%10==1 && n%100!=11 ? 0 : n%10>=2 && n%10<=4 ? 1 : 2);`).

#[derive(Clone, Debug, PartialEq)]
pub struct Forms {
    pub count: usize,
    rule: Rule,
}

#[derive(Clone, Debug, PartialEq)]
enum Rule {
    N,
    Number(u64),
    Not(Box<Rule>),
    Two(&'static str, Box<Rule>, Box<Rule>),
    If(Box<Rule>, Box<Rule>, Box<Rule>),
}

impl Default for Forms {
    /// One and many, as in English.
    fn default() -> Self {
        Forms { count: 2, rule: Rule::Two("!=", Box::new(Rule::N), Box::new(Rule::Number(1))) }
    }
}

impl Forms {
    pub fn parse(line: &str) -> Result<Forms, String> {
        let part = |name: &str| {
            let all = line.split(';').filter_map(|p| p.split_once('='));
            all.map(|(k, v)| (k.trim(), v.trim())).find(|(k, _)| *k == name).map(|(_, v)| v)
        };
        let count = part("nplurals").and_then(|n| n.parse().ok()).filter(|n| (1..=6).contains(n));
        let count = count.ok_or_else(|| format!("no number of forms in «{line}»"))?;
        let rule = part("plural").ok_or_else(|| format!("no rule in «{line}»"))?;
        let tokens = tokens(rule)?;
        let mut left = tokens.as_slice();
        let rule = choice(&mut left)?;
        if let Some(t) = left.first() {
            return Err(format!("«{t}» is not expected in the rule of the plural"));
        }
        Ok(Forms { count, rule })
    }

    pub fn of(&self, n: u64) -> usize {
        (self.rule.at(n) as usize).min(self.count - 1)
    }
}

impl Rule {
    fn at(&self, n: u64) -> u64 {
        match self {
            Rule::N => n,
            Rule::Number(v) => *v,
            Rule::Not(a) => (a.at(n) == 0).into(),
            Rule::If(q, a, b) => if q.at(n) != 0 { a.at(n) } else { b.at(n) },
            Rule::Two(op, a, b) => {
                let (a, b) = (a.at(n), b.at(n));
                match *op {
                    "||" => (a != 0 || b != 0).into(),
                    "&&" => (a != 0 && b != 0).into(),
                    "==" => (a == b).into(),
                    "!=" => (a != b).into(),
                    "<=" => (a <= b).into(),
                    ">=" => (a >= b).into(),
                    "<" => (a < b).into(),
                    ">" => (a > b).into(),
                    "+" => a.wrapping_add(b),
                    "-" => a.wrapping_sub(b),
                    "*" => a.wrapping_mul(b),
                    "/" => a.checked_div(b).unwrap_or(0),
                    _ => a.checked_rem(b).unwrap_or(0),
                }
            }
        }
    }
}

/// The signs of the expression, the long ones first.
const SIGNS: [&str; 18] =
    ["||", "&&", "==", "!=", "<=", ">=", "<", ">", "+", "-", "*", "/", "%", "!", "?", ":", "(", ")"];

/// What binds weaker stands first.
const LEVELS: [&[&str]; 6] =
    [&["||"], &["&&"], &["==", "!="], &["<=", ">=", "<", ">"], &["+", "-"], &["*", "/", "%"]];

fn tokens(rule: &str) -> Result<Vec<&str>, String> {
    let mut out = Vec::new();
    let mut rest = rule.trim_start();
    while let Some(c) = rest.chars().next() {
        let digits = rest.len() - rest.trim_start_matches(|c: char| c.is_ascii_digit()).len();
        let len = if digits > 0 {
            digits
        } else if c == 'n' {
            1
        } else {
            let sign = SIGNS.iter().find(|s| rest.starts_with(**s));
            sign.ok_or_else(|| format!("«{c}» is not expected in the rule of the plural"))?.len()
        };
        out.push(&rest[..len]);
        rest = rest[len..].trim_start();
    }
    Ok(out)
}

fn take<'a>(left: &mut &[&'a str], want: &str) -> Result<&'a str, String> {
    match left.split_first() {
        Some((t, rest)) if *t == want => {
            *left = rest;
            Ok(t)
        }
        _ => Err(format!("«{want}» is missing in the rule of the plural")),
    }
}

fn choice(left: &mut &[&str]) -> Result<Rule, String> {
    let q = level(left, 0)?;
    if take(left, "?").is_err() {
        return Ok(q);
    }
    let a = choice(left)?;
    take(left, ":")?;
    Ok(Rule::If(Box::new(q), Box::new(a), Box::new(choice(left)?)))
}

fn level(left: &mut &[&str], at: usize) -> Result<Rule, String> {
    let Some(signs) = LEVELS.get(at) else { return single(left) };
    let mut a = level(left, at + 1)?;
    while let Some(sign) = left.first().and_then(|t| signs.iter().find(|s| *s == t)) {
        *left = &left[1..];
        a = Rule::Two(sign, Box::new(a), Box::new(level(left, at + 1)?));
    }
    Ok(a)
}

fn single(left: &mut &[&str]) -> Result<Rule, String> {
    let (first, rest) = left.split_first().ok_or("the rule of the plural ends too early")?;
    *left = rest;
    match *first {
        "n" => Ok(Rule::N),
        "!" => Ok(Rule::Not(Box::new(single(left)?))),
        "(" => {
            let inner = choice(left)?;
            take(left, ")")?;
            Ok(inner)
        }
        n => n.parse().map(Rule::Number).map_err(|_| format!("«{n}» is not expected in the rule of the plural")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rules_of_real_languages() {
        let of = |rule: &str, n: &[u64]| {
            let f = Forms::parse(rule).unwrap();
            n.iter().map(|n| f.of(*n)).collect::<Vec<_>>()
        };
        assert_eq!(of("nplurals=2; plural=(n != 1);", &[0, 1, 2, 21]), [1, 0, 1, 1]);
        assert_eq!(of("nplurals=2; plural=(n > 1);", &[0, 1, 2]), [0, 0, 1]);
        assert_eq!(of("nplurals=1; plural=0;", &[0, 1, 5]), [0, 0, 0]);
        let russian = "nplurals=3; plural=(n%10==1 && n%100!=11 ? 0 : n%10>=2 && n%10<=4 && (n%100<12 || n%100>14) ? 1 : 2);";
        assert_eq!(of(russian, &[1, 2, 5, 11, 12, 21, 24, 111]), [0, 1, 2, 2, 2, 0, 1, 2]);
        let arabic = "nplurals=6; plural=(n==0 ? 0 : n==1 ? 1 : n==2 ? 2 : n%100>=3 && n%100<=10 ? 3 : n%100>=11 ? 4 : 5);";
        assert_eq!(of(arabic, &[0, 1, 2, 7, 11, 100]), [0, 1, 2, 3, 4, 5]);
        assert_eq!(of("nplurals=2; plural=!(n==1);", &[1, 3]), [0, 1]);
        assert_eq!(Forms::default().of(1), 0);
        assert_eq!(Forms::default().of(0), 1);
    }

    #[test]
    fn a_wrong_rule_is_told_and_never_runs() {
        for bad in ["", "nplurals=2;", "nplurals=9; plural=n;", "nplurals=2; plural=(n;", "nplurals=2; plural=n+;", "nplurals=2; plural=n n;", "nplurals=2; plural=exit(1);"] {
            assert!(Forms::parse(bad).is_err(), "{bad}");
        }
        // A number out of the forms, or a division by nothing, is still a form.
        assert_eq!(Forms::parse("nplurals=2; plural=n;").unwrap().of(7), 1);
        assert_eq!(Forms::parse("nplurals=2; plural=n%0;").unwrap().of(7), 0);
    }
}
