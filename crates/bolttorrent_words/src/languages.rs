//! What a new translation begins with, and the table of the languages in `languages/README.md`.

use std::{fs, path::Path};

use bolttorrent_lang::{OWN_NAME, po::Po};

use crate::merge::Count;

const ONE_FORM: &str = "nplurals=1; plural=0;";
const ONE_AND_MANY: &str = "nplurals=2; plural=(n != 1);";
const NONE_IS_ONE: &str = "nplurals=2; plural=(n > 1);";
const EAST_SLAVIC: &str = "nplurals=3; plural=(n%10==1 && n%100!=11 ? 0 : n%10>=2 && n%10<=4 && (n%100<12 || n%100>14) ? 1 : 2);";
const CZECH: &str = "nplurals=3; plural=(n==1 ? 0 : n>=2 && n<=4 ? 1 : 2);";

/// The plural forms of the languages people ask for, as gettext and CLDR have them.
const FORMS: &[(&str, &str)] = &[
    ("ar", "nplurals=6; plural=(n==0 ? 0 : n==1 ? 1 : n==2 ? 2 : n%100>=3 && n%100<=10 ? 3 : n%100>=11 ? 4 : 5);"),
    ("be", EAST_SLAVIC),
    ("bg", ONE_AND_MANY),
    ("ca", ONE_AND_MANY),
    ("cs", CZECH),
    ("da", ONE_AND_MANY),
    ("de", ONE_AND_MANY),
    ("el", ONE_AND_MANY),
    ("es", ONE_AND_MANY),
    ("et", ONE_AND_MANY),
    ("eu", ONE_AND_MANY),
    ("fa", NONE_IS_ONE),
    ("fi", ONE_AND_MANY),
    ("fr", NONE_IS_ONE),
    ("he", ONE_AND_MANY),
    ("hi", NONE_IS_ONE),
    ("hr", EAST_SLAVIC),
    ("hu", ONE_AND_MANY),
    ("id", ONE_FORM),
    ("it", ONE_AND_MANY),
    ("ja", ONE_FORM),
    ("kk", ONE_AND_MANY),
    ("ko", ONE_FORM),
    ("lt", "nplurals=3; plural=(n%10==1 && n%100!=11 ? 0 : n%10>=2 && (n%100<10 || n%100>=20) ? 1 : 2);"),
    ("lv", "nplurals=3; plural=(n%10==1 && n%100!=11 ? 0 : n!=0 ? 1 : 2);"),
    ("nb", ONE_AND_MANY),
    ("nl", ONE_AND_MANY),
    ("pl", "nplurals=3; plural=(n==1 ? 0 : n%10>=2 && n%10<=4 && (n%100<12 || n%100>14) ? 1 : 2);"),
    ("pt", ONE_AND_MANY),
    ("pt-BR", NONE_IS_ONE),
    ("ro", "nplurals=3; plural=(n==1 ? 0 : n==0 || (n%100>0 && n%100<20) ? 1 : 2);"),
    ("sk", CZECH),
    ("sl", "nplurals=4; plural=(n%100==1 ? 0 : n%100==2 ? 1 : n%100==3 || n%100==4 ? 2 : 3);"),
    ("sr", EAST_SLAVIC),
    ("sv", ONE_AND_MANY),
    ("th", ONE_FORM),
    ("tr", ONE_AND_MANY),
    ("uk", EAST_SLAVIC),
    ("vi", ONE_FORM),
    ("zh", ONE_FORM),
];

/// The head of a new translation; its texts come from the template.
pub fn empty(code: &str) -> Result<Po, String> {
    let right = code.len() <= 20
        && code.split('-').all(|p| (2..=8).contains(&p.len()) && p.bytes().all(|b| b.is_ascii_alphanumeric()));
    if !right || ["en", "ru"].contains(&code) {
        return Err(format!("«{code}» is not the code of a new language: hu, pt-BR, zh-Hans"));
    }
    let of = |code: &str| FORMS.iter().find(|(c, _)| *c == code).map(|(_, f)| *f);
    let forms = of(code).or_else(|| of(code.split('-').next()?));
    if forms.is_none() {
        eprintln!("The plural forms of {code} are not known here: put the right line into the header.");
    }
    let header = [
        ("Project-Id-Version", "BoltTorrent"),
        ("Report-Msgid-Bugs-To", "https://github.com/Piwqust/BoltTorrent/issues"),
        ("Last-Translator", ""),
        ("Language", code),
        ("MIME-Version", "1.0"),
        ("Content-Type", "text/plain; charset=UTF-8"),
        ("Content-Transfer-Encoding", "8bit"),
        ("Plural-Forms", forms.unwrap_or(ONE_AND_MANY)),
    ];
    Ok(Po {
        notes: vec!["How to translate: languages/README.md".into()],
        header: header.map(|(k, v)| (k.to_owned(), v.to_owned())).into(),
        entries: Vec::new(),
    })
}

/// The language's name in itself, if the file says it.
pub fn name_of(po: &Po) -> Option<String> {
    let own = po.entries.iter().find(|e| (e.ctx.as_deref(), e.id.as_str()) == (Some(OWN_NAME.0), OWN_NAME.1))?;
    own.text.first().filter(|t| !t.is_empty()).cloned()
}

const BEGIN: &str = "<!-- the table is written by `cargo run -p bolttorrent-words` -->";
const END: &str = "<!-- /the table -->";

/// How far each language is, between the two marks of the page.
pub fn write_table(page: &Path, all: &[(String, Option<String>, Count)]) -> Result<(), String> {
    let text = fs::read_to_string(page).map_err(|e| format!("{}: {e}", page.display()))?;
    let (before, rest) = text.split_once(BEGIN).ok_or("languages/README.md has lost the mark of its table")?;
    let (_, after) = rest.split_once(END).ok_or("languages/README.md has lost the end of its table")?;
    let mut table = String::from("| Language | File | Translated |\n| --- | --- | --- |\n");
    table.push_str("| English | in the code | 100 % |\n| Русский | in the code | 100 % |\n");
    for (code, name, count) in all {
        let name = name.as_deref().unwrap_or(code);
        table.push_str(&format!("| {name} | [{code}.po]({code}.po) | {} % |\n", count.percent()));
    }
    let text = format!("{before}{BEGIN}\n{table}{END}{after}");
    fs::write(page, text).map_err(|e| format!("{}: {e}", page.display()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use bolttorrent_lang::{check::check, forms::Forms};

    #[test]
    fn a_new_translation_begins_right() {
        for (code, forms) in FORMS {
            assert!(Forms::parse(forms).is_ok(), "{code}");
            assert_eq!(check(code, &empty(code).unwrap()), Vec::<String>::new());
        }
        assert_eq!(empty("zh-Hans").unwrap().field("Plural-Forms"), Some(ONE_FORM));
        for bad in ["ru", "en", "x", "../a", "hu.po", ""] {
            assert!(empty(bad).is_err(), "{bad}");
        }
    }
}
