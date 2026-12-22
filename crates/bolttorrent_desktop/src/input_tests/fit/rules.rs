//! What is wrong with a painted window: a text cut off, out of its box, over its neighbour.

use std::{cell::RefCell, collections::HashMap, fmt};

use gpui_kit::SharedString;

use super::{
    letters::Letters,
    scene::{Cut, Frame, Panel, Rect, SLACK, Shown},
    sources::{Dictionary, nothing_left},
};
use crate::i18n::said::Said;

/// The words of the window's languages: what a text is made of besides its figures.
pub struct Words {
    /// Every text the languages gave.
    pub said: HashMap<String, Said>,
    /// Those of the sources.
    all: &'static Dictionary,
    /// The said ones the sources have another way (a Mac's names and keys), and the units, months
    /// and weekdays; the longest first.
    more: Vec<String>,
    /// What `own` said of a text: a frame has a hundred of them, and the next one has the same.
    told: RefCell<HashMap<String, bool>>,
}

impl Words {
    pub fn new(said: HashMap<String, Said>) -> Self {
        let all = Dictionary::of(crate::i18n::lang());
        let mut more: Vec<String> = said.keys().map(|k| k.trim().to_owned()).collect();
        more.extend(crate::format::words().into_iter().map(str::to_owned));
        more.retain(|k| k.chars().any(char::is_alphabetic) && !all.has(k));
        more.sort_by_key(|k| std::cmp::Reverse(k.len()));
        more.dedup();
        Words { said, all, more, told: RefCell::default() }
    }

    /// Where in the sources the longest of the window's words in `text` are.
    pub fn place(&self, text: &str) -> Option<String> {
        let word = || self.all.words.iter().find(|w| text.contains(w.0.as_str())).map(|w| w.1.clone());
        self.said.get(text).map(place).or_else(word)
    }

    /// The window's own words and figures alone: nothing is left once they are taken out. The
    /// rest (a name, a path, an address, or a sentence with one in it) may be shortened.
    pub fn own(&self, text: &str) -> bool {
        if let Some(own) = self.told.borrow().get(text) {
            return *own;
        }
        let own = self.said.contains_key(text) || !address(text) && self.made_of_words(text);
        self.told.borrow_mut().insert(text.to_owned(), own);
        own
    }

    fn made_of_words(&self, text: &str) -> bool {
        let more = || self.more.iter().map(String::as_str);
        if !more().any(|w| text.contains(w)) {
            return self.all.makes(text);
        }
        // The units go last: "s" and "at" are in every sentence.
        nothing_left(text, self.all.words.iter().map(|w| w.0.as_str()).chain(more()))
    }
}

/// `views/list/mod.rs:452`.
fn place(said: &Said) -> String {
    let file = said.at.file().replace('\\', "/");
    let file = file.rsplit_once("/src/").map_or(file.as_str(), |f| f.1);
    format!("{file}:{}", said.at.line())
}

/// The labels of `f` that stand in a box: where their words are, the text, how wide it is and how
/// wide the box.
pub fn labels(f: &Frame, words: &Words) -> Vec<(String, String, f32, f32)> {
    let mut out = Vec::new();
    for t in f.texts.iter().filter(|t| t.rows.len() == 1 && t.cut.is_none()) {
        let Some(said) = words.said.get(t.text.as_ref()) else { continue };
        let row = &t.rows[0];
        let boxes = f.panels.iter().filter(|p| p.order <= t.order && p.seen.holds(&row.at));
        let room = boxes.map(|p| p.seen.w()).fold(row.clip.w(), f32::min);
        out.push((place(said), t.text.to_string(), t.width, room));
    }
    out
}

/// An address of the network, or the start of one: figures between dots, colons and dashes.
fn address(text: &str) -> bool {
    let marks = |m: char| text.matches(m).count();
    !text.contains(char::is_whitespace)
        && (marks('.') + marks(':') >= 3 || marks('-') >= 2)
        && text.chars().any(|c| c.is_ascii_digit())
}

/// Something wrong with a text of the window.
#[derive(Clone, Debug)]
pub struct Fault {
    pub text: String,
    /// The rest of the sentence that starts with the text.
    pub what: String,
    /// The place of the text, and the part of the window it is seen in.
    pub at: Rect,
    pub clip: Rect,
    /// Cut off: a list or a page that scrolls may still bring it into sight.
    pub cut: Option<Cut>,
    pub own: bool,
    /// How high above the window's ground it is painted.
    pub order: u32,
    /// Where its words are in the sources.
    pub place: Option<String>,
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "«{}» {}", self.text, self.what)?;
        self.place.as_ref().map_or(Ok(()), |p| write!(f, " ({p})"))
    }
}

/// Everything wrong with `f`, each with the text it is about.
pub fn faults(f: &Frame, words: &Words, letters: &Letters) -> Vec<Fault> {
    let mut out = Vec::new();
    for i in f.icons.iter().filter(|i| i.cut > 2. && i.at.w() > 0.5 && i.at.h() > 0.5) {
        out.push(Fault {
            text: i.name.to_string(),
            what: format!("is cut at the side: {:.0} px of the icon do not show, {:?}", i.cut, i.at),
            at: i.at,
            clip: i.clip,
            cut: Some(Cut::Side(i.cut)),
            own: true,
            order: i.order,
            place: None,
        });
    }
    let mut found = |t: &Shown, text: &str, row: usize, cut: Option<&Cut>, what: String| {
        out.push(Fault {
            text: text.to_owned(),
            what,
            at: t.rows[row].at,
            clip: t.rows[row].clip,
            cut: cut.cloned(),
            own: words.own(text),
            order: t.order,
            place: words.place(text),
        });
    };
    let texts: Vec<&Shown> = f.texts.iter().filter(|t| t.alpha > 0.05).collect();
    for t in &texts {
        let at = t.rows[0].at;
        match &t.cut {
            Some(cut @ Cut::Side(px)) => {
                let what = format!("is cut at the side: {px:.0} px of its {:.0} do not show, {at:?}", t.width);
                found(t, &t.text, 0, Some(cut), what);
            }
            Some(cut @ Cut::Height) => {
                let what = format!("is cut at the top or the bottom: {at:?} in {:?}", t.rows[0].clip);
                found(t, &t.text, 0, Some(cut), what);
            }
            None => {}
        }
        if t.text.contains('…') && !words.said.contains_key(t.text.as_ref()) {
            let start = t.text.split('…').next().unwrap_or_default();
            if start.trim().is_empty() {
                found(t, &t.text, 0, None, format!("is all that shows of a text, {at:?}"));
                continue;
            }
            // What was shaped before it was shortened.
            let mut full = letters.longer(start, t.size);
            full.retain(|x| !x.contains('…') || words.said.contains_key(x.as_ref()));
            // Whole facts and «…» for the rest (`fit_story` of a list's row) is a text of its own;
            // and nothing is lost of a sentence that stands whole beside.
            let facts = start.ends_with(" · ") || start.ends_with(", ");
            let beside = |x: &&SharedString| texts.iter().any(|o| o.text == **x && !matches!(o.cut, Some(Cut::Side(_))));
            if facts && full.iter().any(|x| words.own(x)) || full.iter().filter(|x| words.own(x)).any(|x| beside(&x)) {
                continue;
            }
            // A name that begins like one of the window's texts («qBittorrent 5.1» in the list of
            // peers, «qBittorrent on another computer» in a hint): which of the two it was cannot
            // be told, and a name may be shortened.
            if full.iter().any(|x| !words.own(x)) {
                continue;
            }
            if let Some(full) = full.iter().find(|x| words.own(x)) {
                found(t, full, 0, None, format!("is shortened to «{}», {at:?}", t.text));
            } else if start.trim().chars().count() < 3 && !full.is_empty() {
                found(t, &full[0], 0, None, format!("shows no more than «{}», {at:?}", t.text));
            }
        }
    }
    let solid = |from: u32, to: u32, at: &Rect| {
        f.panels
            .iter()
            .any(|p| p.fill > 0.9 && p.order > from && p.order <= to && p.seen.holds(at))
    };
    // Out of its box.
    for t in &texts {
        for (i, row) in t.rows.iter().enumerate() {
            if let Some(p) = crossed(f, t.order, &row.at)
                && !solid(p.order, t.order, &row.at)
            {
                let what = format!("goes out of its box: {:?} in {:?}", row.at, p.seen);
                found(t, &t.text, i, None, what);
            }
        }
    }
    // Over its neighbour.
    for (i, a) in texts.iter().enumerate() {
        for b in &texts[i + 1..] {
            for (n, ra) in a.rows.iter().enumerate() {
                for rb in &b.rows {
                    if !ra.at.over(&rb.at) {
                        continue;
                    }
                    let (lo, hi) = (a.order.min(b.order), a.order.max(b.order));
                    if solid(lo, hi, &ra.at.and(&rb.at)) {
                        continue;
                    }
                    found(a, &a.text, n, None, format!("and «{}» lie over each other: {:?} and {:?}", b.text, ra.at, rb.at));
                }
            }
        }
        for icon in &f.icons {
            for (n, ra) in a.rows.iter().enumerate() {
                if !ra.at.over(&icon.at) {
                    continue;
                }
                let (lo, hi) = (a.order.min(icon.order), a.order.max(icon.order));
                if solid(lo, hi, &ra.at.and(&icon.at)) {
                    continue;
                }
                found(a, &a.text, n, None, format!("lies over the icon {}: {:?} and {:?}", icon.name, ra.at, icon.at));
            }
        }
    }
    out
}

/// The box a line of text stands in and sticks out of.
fn crossed<'a>(f: &'a Frame, order: u32, row: &Rect) -> Option<&'a Panel> {
    let mid = (row.t + row.b) / 2.;
    // Not a scrollbar's thumb or a line between two panes.
    f.panels.iter().filter(|p| p.order <= order && p.seen.w() > 10.).find(|p| {
        let s = &p.seen;
        s.t < mid && s.b > mid
            && s.h() > row.h() * 0.8
            // It holds a part of the line, and the line goes on past its side.
            && s.and(row).w() > 2.
            && (row.l + SLACK < s.l || row.r > s.r + SLACK)
            // The filled part of a bar with the text over the whole of it.
            && !f.panels.iter().any(|q| {
                q.order <= order
                    && (q.seen.t - s.t).abs() <= 2.
                    && (q.seen.b - s.b).abs() <= 2.
                    && q.seen.l <= row.l + SLACK
                    && q.seen.r + SLACK >= row.r
            })
    })
}
