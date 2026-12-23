//! A translation file (gettext's PO): what Poedit, Weblate, Crowdin and a plain text editor write.
//! `build.rs` reads the files of `languages/` with this module too, so it uses `std` alone.

/// One text of a file with its translation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    /// `# …`: the translator's own notes.
    pub notes: Vec<String>,
    /// `#. …`: what the program says about the text.
    pub hints: Vec<String>,
    /// `#: …`: the files it is in.
    pub places: Vec<String>,
    /// `#, …` without `fuzzy`.
    pub flags: Vec<String>,
    /// The English text changed since: the translation has to be looked at again.
    pub fuzzy: bool,
    /// `#| msgid …`: the English text it was translated from.
    pub was: Option<String>,
    /// `#~`: no longer in the program.
    pub gone: bool,
    /// Which meaning of the English words this is, when they have several.
    pub ctx: Option<String>,
    pub id: String,
    pub plural: Option<String>,
    /// One text, or one for each plural form.
    pub text: Vec<String>,
}

impl Entry {
    /// Every form has its words, and nobody has to look at them again.
    pub fn done(&self) -> bool {
        !self.fuzzy && !self.gone && !self.text.is_empty() && self.text.iter().all(|t| !t.is_empty())
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Po {
    /// The lines of the entry with no English text, as (name, value).
    pub header: Vec<(String, String)>,
    /// The notes above it.
    pub notes: Vec<String>,
    pub entries: Vec<Entry>,
}

impl Po {
    pub fn field(&self, name: &str) -> Option<&str> {
        let own = self.header.iter().find(|(k, _)| k.eq_ignore_ascii_case(name));
        own.map(|(_, v)| v.as_str()).filter(|v| !v.is_empty())
    }

    pub fn parse(text: &str) -> Result<Po, String> {
        let mut out = Po::default();
        let mut now = Entry::default();
        // What a line that starts with a quote goes on with.
        let mut part = Part::Nothing;
        let mut begun = false;
        for (i, line) in text.trim_start_matches('\u{feff}').lines().enumerate() {
            let line = line.trim();
            let bad = |what: &str| format!("line {}: {what}: {line}", i + 1);
            let (gone, rest) = match line.strip_prefix("#~") {
                Some(rest) => (true, rest.trim_start()),
                None => (false, line),
            };
            // A comment or a new text ends the entry before it.
            let starts = rest.starts_with('#') || rest.starts_with("msgctxt") || word(rest) == "msgid";
            if begun && (rest.is_empty() || (starts && matches!(part, Part::Text(_)))) {
                out.push(std::mem::take(&mut now));
                (part, begun) = (Part::Nothing, false);
            }
            if rest.is_empty() {
                continue;
            }
            now.gone |= gone;
            if let Some(comment) = rest.strip_prefix('#') {
                let said = || comment[1..].trim().to_owned();
                match comment.chars().next() {
                    Some('.') => now.hints.push(said()),
                    Some(':') => now.places.extend(comment[1..].split_whitespace().map(str::to_owned)),
                    Some(',') => {
                        for flag in comment[1..].split(',').map(str::trim) {
                            match flag {
                                "fuzzy" => now.fuzzy = true,
                                "" => {}
                                flag => now.flags.push(flag.to_owned()),
                            }
                        }
                    }
                    Some('|') => {
                        let was = comment[1..].trim();
                        if let Some(text) = was.strip_prefix("msgid ") {
                            now.was = Some(quoted(text).ok_or_else(|| bad("no closing quote"))?);
                        } else if let (true, Some(was)) = (was.starts_with('"'), &mut now.was) {
                            was.push_str(&quoted(comment[1..].trim()).ok_or_else(|| bad("no closing quote"))?);
                        }
                    }
                    _ => now.notes.push(comment.trim().to_owned()),
                }
                continue;
            }
            let (name, text) = match rest.find('"') {
                Some(at) => (rest[..at].trim(), &rest[at..]),
                None => return Err(bad("not a line of a PO file")),
            };
            let text = quoted(text).ok_or_else(|| bad("no closing quote"))?;
            match name {
                "" => match &part {
                    Part::Ctx => now.ctx.get_or_insert_default().push_str(&text),
                    Part::Id => now.id.push_str(&text),
                    Part::Plural => now.plural.get_or_insert_default().push_str(&text),
                    Part::Text(n) => now.text[*n].push_str(&text),
                    Part::Nothing => return Err(bad("a text that belongs to nothing")),
                },
                "msgctxt" => (now.ctx, part) = (Some(text), Part::Ctx),
                "msgid" => (now.id, part, begun) = (text, Part::Id, true),
                "msgid_plural" => (now.plural, part) = (Some(text), Part::Plural),
                name if begun && name.starts_with("msgstr") => {
                    let n = name["msgstr".len()..].trim_matches(['[', ']']);
                    let n = if n.is_empty() { Some(0) } else { n.parse().ok() };
                    if n != Some(now.text.len()) {
                        return Err(bad("the forms are not in their order"));
                    }
                    now.text.push(text);
                    part = Part::Text(now.text.len() - 1);
                }
                _ => return Err(bad("not a line of a PO file")),
            }
        }
        if begun {
            out.push(now);
        }
        Ok(out)
    }

    fn push(&mut self, e: Entry) {
        if !e.id.is_empty() || e.gone {
            self.entries.push(e);
        } else if self.header.is_empty() {
            let lines = e.text.first().map_or("", String::as_str).lines();
            let fields = lines.filter_map(|l| l.split_once(':'));
            self.header = fields.map(|(k, v)| (k.trim().to_owned(), v.trim().to_owned())).collect();
            self.notes = e.notes;
        }
    }

    /// The file as gettext's own tools write it, but with whole texts on one line: a change of a
    /// word is then one line of a pull request.
    pub fn write(&self) -> String {
        let mut out = String::new();
        let mut line = |parts: &[&str]| {
            parts.iter().for_each(|p| out.push_str(p));
            out.push('\n');
        };
        self.notes.iter().for_each(|n| line(&["# ", n]));
        line(&["msgid \"\""]);
        line(&["msgstr \"\""]);
        for (k, v) in &self.header {
            line(&[&quote(&format!("{k}: {v}\n"))]);
        }
        for e in &self.entries {
            line(&[]);
            e.notes.iter().for_each(|n| line(&["# ", n]));
            e.hints.iter().for_each(|n| line(&["#. ", n]));
            e.places.iter().for_each(|n| line(&["#: ", n]));
            let fuzzy = e.fuzzy.then_some("fuzzy");
            let flags: Vec<&str> = fuzzy.into_iter().chain(e.flags.iter().map(String::as_str)).collect();
            if !flags.is_empty() {
                line(&["#, ", &flags.join(", ")]);
            }
            if let Some(was) = &e.was {
                line(&["#| msgid ", &quote(was)]);
            }
            let old = if e.gone { "#~ " } else { "" };
            if let Some(ctx) = &e.ctx {
                line(&[old, "msgctxt ", &quote(ctx)]);
            }
            line(&[old, "msgid ", &quote(&e.id)]);
            if let Some(plural) = &e.plural {
                line(&[old, "msgid_plural ", &quote(plural)]);
                for (i, t) in e.text.iter().enumerate() {
                    line(&[old, &format!("msgstr[{i}] "), &quote(t)]);
                }
            } else {
                line(&[old, "msgstr ", &quote(e.text.first().map_or("", String::as_str))]);
            }
        }
        out
    }
}

enum Part {
    Nothing,
    Ctx,
    Id,
    Plural,
    Text(usize),
}

fn word(s: &str) -> &str {
    s.split([' ', '\t', '"']).next().unwrap_or_default()
}

/// `"a \"b\""` as `a "b"`.
fn quoted(s: &str) -> Option<String> {
    let s = s.strip_prefix('"')?.strip_suffix('"')?;
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        match c {
            '\\' => match chars.next()? {
                'n' => out.push('\n'),
                't' => out.push('\t'),
                'r' => out.push('\r'),
                c => out.push(c),
            },
            '"' => return None,
            c => out.push(c),
        }
    }
    Some(out)
}

fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            '\r' => out.push_str("\\r"),
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}
