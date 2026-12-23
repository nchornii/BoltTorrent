//! A translated sentence with its values put in: `{n}` in it is what `Lf!` calls `n`.

/// `template` with its values. `{{` and `}}` are the signs themselves, and a name nobody knows
/// stays as it is written, so a slip in a translation is seen and breaks nothing.
pub fn fill(template: &str, values: &[(&str, String)]) -> String {
    let mut out = String::with_capacity(template.len() + 16 * values.len());
    for piece in pieces(template) {
        match piece {
            Piece::Text(t) => out.push_str(t),
            Piece::Value(name) => match values.iter().find(|(n, _)| *n == name) {
                Some((_, v)) => out.push_str(v),
                None => {
                    out.push('{');
                    out.push_str(name);
                    out.push('}');
                }
            },
        }
    }
    out
}

/// `template` with its `{}`s filled one after another; a translation that wants them in another
/// order numbers them from nought, `{1} … {0}`.
pub fn fill_in_order(template: &str, values: &[&str]) -> String {
    let mut out = String::with_capacity(template.len() + 16 * values.len());
    let mut next = 0;
    for piece in pieces(template) {
        match piece {
            Piece::Text(t) => out.push_str(t),
            Piece::Value(n) => {
                let at = n.parse().unwrap_or(next);
                next += 1;
                out.push_str(values.get(at).copied().unwrap_or_default());
            }
        }
    }
    out
}

/// The names in the braces of a text, each once, in their order.
pub fn names(template: &str) -> Vec<&str> {
    let mut out = Vec::new();
    for piece in pieces(template) {
        if let Piece::Value(name) = piece
            && !out.contains(&name)
        {
            out.push(name);
        }
    }
    out
}

enum Piece<'a> {
    Text(&'a str),
    Value(&'a str),
}

fn pieces(template: &str) -> impl Iterator<Item = Piece<'_>> {
    let mut rest = template;
    std::iter::from_fn(move || {
        if rest.is_empty() {
            return None;
        }
        let at = rest.find(['{', '}']).unwrap_or(rest.len());
        if at > 0 {
            let (text, then) = rest.split_at(at);
            rest = then;
            return Some(Piece::Text(text));
        }
        if rest.starts_with("{{") || rest.starts_with("}}") {
            let sign = &rest[..1];
            rest = &rest[2..];
            return Some(Piece::Text(sign));
        }
        // `{n:.1}` as the English text has it: how a number is written is said once, there.
        if let Some(end) = rest.find('}').filter(|_| rest.starts_with('{')) {
            let inner = &rest[1..end];
            rest = &rest[end + 1..];
            return Some(Piece::Value(inner.split(':').next().unwrap_or(inner).trim()));
        }
        let sign = &rest[..1];
        rest = &rest[1..];
        Some(Piece::Text(sign))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_go_where_the_translation_wants_them() {
        let values = [("n", "3".to_owned()), ("name", "a {n} b".to_owned())];
        assert_eq!(fill("{name}: {n}", &values), "a {n} b: 3");
        assert_eq!(fill("{n:.1} из {{n}} {none} }", &values), "3 из {n} {none} }");
        assert_eq!(fill("{", &values), "{");
        assert_eq!(names("{n} {name:>3} {{x}} {n}"), ["n", "name"]);
        assert_eq!(fill_in_order("{} of {}", &["a", "b"]), "a of b");
        assert_eq!(fill_in_order("{1}: {0}", &["a", "b"]), "b: a");
    }
}
