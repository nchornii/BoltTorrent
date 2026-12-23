//! «Итоги месяца» as a picture to share: 1200 by 630, drawn by the program itself with the
//! window's own letters (Inter) and the colours of the theme that is on. It is not a photograph
//! of the window, so it looks the same whatever the window's size and text size are.
//!
//! The name of the best torrent is there only when it was asked for (`Sheet::name`).

use gpui_kit::Hsla;
use tiny_skia::{Color, FillRule, Paint, Path, PathBuilder, Pixmap, Rect, Transform};
use ttf_parser::{
    Face, GlyphId,
    gpos::{PairAdjustment, PositioningSubtable},
};

use chrono::{Datelike as _, NaiveDate};

use crate::{format, i18n::{L, Lf}, theme::{self, Palette}};

use super::{
    data::month_start,
    month::{Facts, day_full, title},
    ui::Skin,
};

pub const W: u32 = 1200;
pub const H: u32 = 630;
/// The margin of the picture, and the second column.
const EDGE: f32 = 64.;
const MID: f32 = 624.;

/// The colours the picture takes from the theme, every one of them opaque on its ground.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ink {
    ground: Hsla,
    text: Hsla,
    text_2: Hsla,
    text_3: Hsla,
    line: Hsla,
    accent: Hsla,
    bar: Hsla,
    quiet: Hsla,
}

impl Ink {
    pub fn of(p: &Palette) -> Self {
        let skin = Skin::new(p, false);
        // The window may be see-through (Mica): the picture is not.
        let ground = Hsla { a: 1., ..p.bg };
        let on = |c: Hsla| ground.blend(c);
        Self {
            ground,
            text: on(p.text),
            text_2: on(p.text_2),
            text_3: on(p.text_3),
            line: on(p.line_2),
            accent: on(skin.accent),
            bar: on(skin.accent.opacity(skin.accent.a * 0.42)),
            quiet: on(skin.off()),
        }
    }
}

/// What stands on the picture, in words already.
#[derive(Clone, Debug, PartialEq)]
pub struct Sheet {
    month: NaiveDate,
    title: String,
    under: String,
    /// Sent and received: the word, the number, its unit, the change and whether it is good.
    sums: [(String, String, String, String, bool); 2],
    /// The best torrent and the busiest day: the word, the thing, a word on it.
    facts: Vec<(String, String, String)>,
    /// Every day of the month; None: still to come, or before the history.
    bars: Vec<Option<u64>>,
    busiest: Option<usize>,
}

impl Sheet {
    /// `named`: with the name of the best torrent.
    pub fn new(f: &Facts, named: bool) -> Self {
        let sum = |word: &str, v: u64, c: Option<(String, String, bool)>, good: bool| {
            let (n, unit) = super::split_unit(format::bytes(v));
            let (said, more) = c.map_or_else(Default::default, |(what, than, more)| {
                (format!("{what}{than}"), more)
            });
            (word.to_owned(), n, unit, said, more && good)
        };
        let mut facts = Vec::new();
        if let Ok(top) = &f.top {
            let word = L("Best torrent", "Лучшая раздача").to_owned();
            facts.push(match drawable(&top.name).filter(|_| named) {
                Some(name) => (word, name, f.top_words()),
                // Without the name the number is the thing.
                None => match f.top_parts() {
                    Some((size, copies)) => (word, size, copies),
                    None => (word, f.top_words(), String::new()),
                },
            });
        }
        if let Some((day, up, down)) = f.busiest {
            facts.push((
                L("Busiest day", "Самый активный день").to_owned(),
                day_full(day),
                format!("↑ {}   ↓ {}", format::bytes(up), format::bytes(down)),
            ));
        }
        let n = (month_start(f.month) + chrono::Months::new(1) - chrono::Days::new(1)).day();
        Self {
            month: f.month,
            title: title(f.month),
            under: match (f.from, f.going) {
                (_, true) => L("Month in review, so far", "Итоги месяца, пока он идёт").to_owned(),
                (Some(from), _) => Lf!(
                    "Month in review, since {day}",
                    "Итоги месяца, с {day}",
                    day = day_full(from),
                ),
                _ => L("Month in review", "Итоги месяца").to_owned(),
            },
            sums: [
                sum(L("Sent", "Отдано"), f.up, f.sent(), true),
                sum(L("Received", "Скачано"), f.down, f.received(), false),
            ],
            facts,
            bars: (0..n as usize)
                .map(|i| f.days.get(i).copied().flatten().map(|(up, down)| up + down))
                .collect(),
            busiest: f.busiest.map(|(d, ..)| d.day0() as usize),
        }
    }

    /// "BoltTorrent-2026-11.png".
    pub fn file_name(&self) -> String {
        format!("BoltTorrent-{}.png", self.month.format("%Y-%m"))
    }
}

/// `name` without the signs Inter has no shapes for (an emoji, a bracket of another script);
/// None when most of its letters are such: a Japanese name cannot stand on the picture.
pub fn drawable(name: &str) -> Option<String> {
    let face = Letters::new(Cut::Bold)?.face;
    let has = |c: char| c.is_whitespace() || face.glyph_index(c).is_some();
    let letters = name.chars().filter(|c| c.is_alphanumeric());
    let (known, all) = letters.fold((0, 0), |(k, n), c| (k + usize::from(has(c)), n + 1));
    if known * 5 < all * 4 || known == 0 {
        return None;
    }
    let kept: String = name.chars().filter(|c| has(*c)).collect();
    Some(kept.split_whitespace().collect::<Vec<_>>().join(" "))
}

// ---- the letters --------------------------------------------------------------------------------

#[derive(Clone, Copy)]
enum Cut {
    Regular,
    Bold,
    Display,
}

/// A font of the window, to draw with.
struct Letters {
    face: Face<'static>,
}

/// A glyph's outline into a path, in the font's units with y up.
struct Outline(PathBuilder);

impl ttf_parser::OutlineBuilder for Outline {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to(x, y);
    }
    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to(x, y);
    }
    fn quad_to(&mut self, x1: f32, y1: f32, x: f32, y: f32) {
        self.0.quad_to(x1, y1, x, y);
    }
    fn curve_to(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, x: f32, y: f32) {
        self.0.cubic_to(x1, y1, x2, y2, x, y);
    }
    fn close(&mut self) {
        self.0.close();
    }
}

impl Letters {
    fn new(cut: Cut) -> Option<Self> {
        let file = match cut {
            Cut::Regular => theme::FONTS[0],
            Cut::Bold => theme::FONTS[2],
            Cut::Display => theme::FONTS[5],
        };
        Face::parse(file, 0).ok().map(|face| Self { face })
    }

    /// How much closer (or farther) two letters stand: the font's own pairs.
    fn kern(&self, a: GlyphId, b: GlyphId) -> f32 {
        let Some(gpos) = self.face.tables().gpos else {
            return 0.;
        };
        let lookups = gpos
            .features
            .into_iter()
            .filter(|f| f.tag == ttf_parser::Tag::from_bytes(b"kern"))
            .flat_map(|f| f.lookup_indices)
            .filter_map(|i| gpos.lookups.get(i));
        for lookup in lookups {
            for sub in lookup.subtables.into_iter::<PositioningSubtable>() {
                let PositioningSubtable::Pair(pair) = sub else {
                    continue;
                };
                let Some(i) = pair.coverage().get(a) else {
                    continue;
                };
                let found = match pair {
                    PairAdjustment::Format1 { sets, .. } => sets.get(i).and_then(|s| s.get(b)),
                    PairAdjustment::Format2 { classes, matrix, .. } => {
                        matrix.get((classes.0.get(a), classes.1.get(b)))
                    }
                };
                // The first subtable that knows the pair has the say.
                if let Some((first, _)) = found {
                    return f32::from(first.x_advance);
                }
            }
        }
        0.
    }

    /// The glyphs of `text` with where each begins, and the whole width, in the font's units.
    fn line(&self, text: &str) -> (Vec<(GlyphId, f32)>, f32) {
        let (mut x, mut last) = (0., None);
        let mut out = Vec::new();
        for c in text.chars() {
            let c = if c == '\u{a0}' { ' ' } else { c };
            let Some(g) = self.face.glyph_index(c) else {
                continue;
            };
            x += last.map_or(0., |l| self.kern(l, g));
            out.push((g, x));
            x += f32::from(self.face.glyph_hor_advance(g).unwrap_or(0));
            last = Some(g);
        }
        (out, x)
    }

    fn width(&self, text: &str, size: f32) -> f32 {
        self.line(text).1 * size / f32::from(self.face.units_per_em())
    }

    /// `text` cut to `room` with an ellipsis.
    fn fit(&self, text: &str, size: f32, room: f32) -> String {
        if self.width(text, size) <= room {
            return text.to_owned();
        }
        let mut cut: Vec<char> = text.chars().collect();
        while cut.pop().is_some() {
            let s = format!("{}…", cut.iter().collect::<String>().trim_end());
            if self.width(&s, size) <= room {
                return s;
            }
        }
        String::new()
    }

    fn path(&self, text: &str) -> Option<Path> {
        let mut out = Outline(PathBuilder::new());
        for (g, x) in self.line(text).0 {
            let mut one = Outline(PathBuilder::new());
            self.face.outline_glyph(g, &mut one);
            if let Some(p) = one.0.finish().and_then(|p| p.transform(Transform::from_translate(x, 0.))) {
                out.0.push_path(&p);
            }
        }
        out.0.finish()
    }
}

// ---- the picture --------------------------------------------------------------------------------

struct Board {
    pix: Pixmap,
    /// The picture's pixels in one of the drawing's.
    k: f32,
    regular: Letters,
    bold: Letters,
    display: Letters,
}

fn color(c: Hsla) -> Color {
    let c = c.to_rgb();
    let u = |v: f32| v.clamp(0., 1.);
    Color::from_rgba(u(c.r), u(c.g), u(c.b), u(c.a)).unwrap_or(Color::BLACK)
}

impl Board {
    fn letters(&self, cut: Cut) -> &Letters {
        match cut {
            Cut::Regular => &self.regular,
            Cut::Bold => &self.bold,
            Cut::Display => &self.display,
        }
    }

    fn fill(&mut self, path: &Path, at: Transform, c: Hsla) {
        let mut paint = Paint::default();
        paint.set_color(color(c));
        let at = at.post_scale(self.k, self.k);
        self.pix.fill_path(path, &paint, FillRule::Winding, at, None);
    }

    /// Text from `x` on the line `y`; gives where it ends.
    fn text(&mut self, cut: Cut, size: f32, (x, y): (f32, f32), c: Hsla, text: &str) -> f32 {
        let letters = self.letters(cut);
        let k = size / f32::from(letters.face.units_per_em());
        let end = x + letters.width(text, size);
        if let Some(path) = letters.path(text) {
            self.fill(&path, Transform::from_row(k, 0., 0., -k, x, y), c);
        }
        end
    }

    fn rect(&mut self, [x0, y0, x1, y1]: [f32; 4], c: Hsla) {
        if let Some(r) = Rect::from_ltrb(x0, y0, x1, y1) {
            self.fill(&PathBuilder::from_rect(r), Transform::identity(), c);
        }
    }

    /// The bolt of the name, `size` square. Its file has straight lines and corners rounded by
    /// arcs smaller than a pixel here: each arc is taken as the line to its end.
    fn sign(&mut self, size: f32, (x, y): (f32, f32), c: Hsla) {
        let svg = crate::brand::FILES.iter().find(|(p, _)| *p == "brand/sign.svg");
        let Some(d) = svg
            .and_then(|(_, svg)| std::str::from_utf8(svg).ok())
            .and_then(|svg| svg.split(" d=\"").nth(1)?.split('"').next())
        else {
            return;
        };
        let mut path = PathBuilder::new();
        for part in d.split_inclusive('Z') {
            for (i, at) in part.match_indices(['M', 'L', 'A', 'H', 'V', 'Z']) {
                let rest = &part[i + 1..];
                let end = rest.find(|c: char| c.is_ascii_uppercase()).unwrap_or(rest.len());
                let n: Vec<f32> = rest[..end]
                    .split([' ', ','])
                    .filter_map(|n| n.parse().ok())
                    .collect();
                match (at, n.last_chunk::<2>()) {
                    ("M", Some(&[x, y])) => path.move_to(x, y),
                    ("L" | "A", Some(&[x, y])) => path.line_to(x, y),
                    ("Z", _) => path.close(),
                    _ => {}
                }
            }
        }
        if let Some(path) = path.finish() {
            let k = size / 100.;
            self.fill(&path, Transform::from_row(k, 0., 0., k, x, y), c);
        }
    }
}

/// Draws the sheet, `width` pixels wide; None only when there is no memory for it.
pub fn draw(s: &Sheet, ink: &Ink, width: u32) -> Option<Pixmap> {
    let k = width as f32 / W as f32;
    let mut b = Board {
        pix: Pixmap::new(width.max(1), ((H as f32 * k).round() as u32).max(1))?,
        k,
        regular: Letters::new(Cut::Regular)?,
        bold: Letters::new(Cut::Bold)?,
        display: Letters::new(Cut::Display)?,
    };
    b.pix.fill(color(ink.ground));
    let right = W as f32 - EDGE;

    // Whose it is and of when.
    b.text(Cut::Regular, 24., (EDGE, 86.), ink.text_3, &s.under);
    b.text(Cut::Display, 56., (EDGE - 3., 142.), ink.text, &s.title);
    let brand = "BoltTorrent";
    let w = b.bold.width(brand, 26.);
    b.text(Cut::Bold, 26., (right - w, 86.), ink.text, brand);
    b.sign(30., (right - w - 40., 62.), ink.accent);

    // The two sums.
    for (i, (word, n, unit, said, good)) in s.sums.iter().enumerate() {
        let x = if i == 0 { EDGE } else { MID };
        b.text(Cut::Regular, 24., (x, 212.), ink.text_3, word);
        let end = b.text(Cut::Display, 88., (x - 5., 298.), ink.text, n);
        b.text(Cut::Bold, 34., (end + 12., 298.), ink.text_2, unit);
        b.text(Cut::Regular, 24., (x, 338.), if *good { ink.accent } else { ink.text_2 }, said);
    }
    b.rect([EDGE, 366., right, 367.], ink.line);

    // The torrent and the day.
    for (i, (word, thing, said)) in s.facts.iter().enumerate() {
        let x = if i == 0 { EDGE } else { MID };
        let room = if i + 1 < s.facts.len() { MID - EDGE - 32. } else { right - x };
        b.text(Cut::Regular, 22., (x, 408.), ink.text_3, word);
        let thing = b.bold.fit(thing, 32., room);
        b.text(Cut::Bold, 32., (x, 448.), ink.text, &thing);
        b.text(Cut::Regular, 22., (x, 480.), ink.text_2, said);
    }

    // The days.
    let (top, bottom) = (506., 572.);
    let most = s.bars.iter().flatten().copied().max().unwrap_or(0).max(1) as f32;
    let step = (right - EDGE) / s.bars.len().max(1) as f32;
    for (i, v) in s.bars.iter().enumerate() {
        let x = EDGE + i as f32 * step;
        let (tall, c) = match v {
            Some(v) if *v > 0 => (
                ((bottom - top) * *v as f32 / most).max(3.),
                if s.busiest == Some(i) { ink.accent } else { ink.bar },
            ),
            _ => (3., ink.quiet),
        };
        b.rect([x, bottom - tall, x + step - 6., bottom], c);
        let near = s.busiest.is_some_and(|b| b != i && b.abs_diff(i) < 2);
        if s.busiest == Some(i) || ((i == 0 || i + 1 == s.bars.len()) && !near) {
            let day = (i + 1).to_string();
            let x = x + (step - 6. - b.regular.width(&day, 18.)) / 2.;
            let c = if s.busiest == Some(i) { ink.text_2 } else { ink.text_3 };
            b.text(Cut::Regular, 18., (x, 598.), c, &day);
        }
    }
    Some(b.pix)
}

/// The picture as a PNG.
pub fn png(s: &Sheet, ink: &Ink) -> Option<Vec<u8>> {
    draw(s, ink, W)?.encode_png().ok()
}

/// The picture for the window: BGRA, as GPUI takes it.
pub fn bgra(s: &Sheet, ink: &Ink, width: u32) -> Option<(Vec<u8>, u32, u32)> {
    let pix = draw(s, ink, width)?;
    let (w, h) = (pix.width(), pix.height());
    let mut bytes = pix.take();
    for p in bytes.as_chunks_mut::<4>().0 {
        p.swap(0, 2);
    }
    Some((bytes, w, h))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        i18n::{Lang, TEST_LOCK, set_lang},
        prefs::Look,
        views::stats::month::{NoTop, Top},
    };

    fn date(s: &str) -> NaiveDate {
        format::parse_ymd(s).unwrap()
    }

    fn facts() -> Facts {
        Facts {
            month: date("2026-11-01"),
            going: false,
            from: None,
            up: 198 << 30,
            down: 46 << 30,
            before: Some((165 << 30, 0)),
            top: Ok(Top {
                hash: "a".into(),
                name: "Сезон 2, the return".into(),
                up: 41 << 30,
                copies: Some(3.2),
            }),
            busiest: Some((date("2026-11-27"), 36 << 30, 4 << 30)),
            days: (0..30).map(|i| Some((i << 30, 0))).collect(),
        }
    }

    fn ink(look: Look, dark: bool) -> Ink {
        Ink::of(&Palette::new(dark, crate::api::Kind::Intake, true, look))
    }

    /// A name goes on the picture only when it was asked for.
    #[test]
    fn the_name_is_asked_for() {
        let _g = TEST_LOCK.lock();
        set_lang(Lang::Ru);
        let said = |s: &Sheet| format!("{s:?}");
        let plain = Sheet::new(&facts(), false);
        assert!(!said(&plain).contains("Сезон"));
        assert_eq!(plain.facts[0].2, "это 3,2\u{a0}полной копии");
        assert!(said(&Sheet::new(&facts(), true)).contains("Сезон 2, the return"));
        let nobody = Facts { top: Err(NoTop::NotCounted), ..facts() };
        assert_eq!(Sheet::new(&nobody, true).facts.len(), 1, "what is not known is not on it");
        assert_eq!(plain.file_name(), "BoltTorrent-2026-11.png");
        set_lang(Lang::En);
    }

    #[test]
    fn a_name_is_written_with_the_letters_there_are() {
        assert_eq!(drawable("Кино 🎬 2026 [1080p]").as_deref(), Some("Кино 2026 [1080p]"));
        assert_eq!(drawable("映画 第一話"), None);
        assert_eq!(drawable("🎬🎬"), None);
    }

    /// The picture is of its size, opaque, on the theme's ground, and the words are on it.
    #[test]
    fn it_is_drawn_in_every_theme() {
        let _g = TEST_LOCK.lock();
        for lang in [Lang::En, Lang::Ru] {
            set_lang(lang);
            for look in [Look::Tablo, Look::Classic] {
                for dark in [true, false] {
                    let ink = ink(look, dark);
                    let pix = draw(&Sheet::new(&facts(), true), &ink, W).unwrap();
                    assert_eq!((pix.width(), pix.height()), (W, H));
                    let ground = pix.pixel(2, 2).unwrap();
                    assert!(pix.pixels().iter().all(|p| p.alpha() == 255));
                    let drawn = pix.pixels().iter().filter(|p| **p != ground).count();
                    assert!(drawn > 30_000, "{lang:?} {look:?} {dark}: {drawn}");
                    // Nothing runs off the margins.
                    let edge = |x: u32, y: u32| pix.pixel(x, y).unwrap() == ground;
                    assert!((0..H).all(|y| edge(20, y) && edge(W - 20, y)));
                    assert!((0..W).all(|x| edge(x, 20) && edge(x, H - 12)));
                }
            }
        }
        set_lang(Lang::En);
    }

    /// Pairs of letters stand as the font wants them.
    #[test]
    fn letters_are_kerned() {
        let l = Letters::new(Cut::Bold).unwrap();
        let apart = l.width("A", 100.) + l.width("V", 100.);
        assert!(l.width("AV", 100.) < apart - 1.);
        assert_eq!(l.fit("Kino", 20., 500.), "Kino");
        let cut = l.fit("A very long name of a torrent", 20., 100.);
        assert!(cut.ends_with('…') && l.width(&cut, 20.) <= 100., "{cut}");
    }
}
