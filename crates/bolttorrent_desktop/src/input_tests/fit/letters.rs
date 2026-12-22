//! The letters of the layout check: the widths and the ink of Inter, read from the fonts the
//! program carries, so that every system lays the window out the same way. Nothing is drawn;
//! instead every glyph gets a number of its own, and the number says which text it belongs to and
//! which letter of it it is (`Letters::glyph`). What the window paints can then be read back.
//!
//! Inter is what Windows shows, and it is wider than Segoe UI and San Francisco (the Mac's own
//! font): a text that fits here fits there. A monospaced font is taken as 0.6 of its size, as wide
//! as the widest of the ones the program asks for (Menlo, Cascadia Mono, Consolas).

use std::{borrow::Cow, collections::HashMap, sync::Mutex};

use gpui_kit::{
    Bounds, DevicePixels, Font, FontId, FontMetrics, FontRun, GlyphId, LineLayout, Pixels,
    PlatformTextSystem, RenderGlyphParams, ShapedGlyph, ShapedGlyphs, ShapedRun, SharedString, Size,
    TextRenderingMode, point, px, size,
};
use ttf_parser::{Face, gsub::SubstitutionSubtable};

use crate::theme;

/// The fonts of `theme::FONTS`, by weight: the text cut, then the display cut.
const TEXT: [u16; 4] = [400, 500, 600, 700];
const DISPLAY: [u16; 3] = [500, 600, 700];
/// Added to a font's number: figures of one width (`theme::tnum`), and a monospaced font.
const TNUM: usize = 100;
const MONO: usize = 200;
const MONO_EM: f32 = 0.6;

/// One letter as it is painted: from its place on the baseline, at the size of its text.
#[derive(Clone, Copy, Debug)]
pub struct Glyph {
    /// The text (`Letters::text`), and which letter of it.
    pub line: usize,
    pub nth: usize,
    /// How far from the start of the unwrapped line it stands.
    pub x: f32,
    /// Its ink, from its own place: left, top, right, bottom (down is more). Empty for a space.
    pub ink: [f32; 4],
}

/// A text as it was shaped.
#[derive(Clone, Debug)]
pub struct Text {
    pub text: SharedString,
    pub size: f32,
    pub width: f32,
    /// The number of its first glyph; one for each letter from there on.
    pub first: usize,
    pub count: usize,
}

struct Cut {
    face: Face<'static>,
    /// The figures of one width.
    tnum: HashMap<u16, u16>,
}

/// A text that was to be shaped: its size, and which font each run of it has.
type Asked = (String, u32, Vec<(usize, usize)>);

#[derive(Default)]
struct Shaped {
    texts: Vec<Text>,
    glyphs: Vec<Glyph>,
    /// What was shaped already, with the numbers it got.
    lines: HashMap<Asked, LineLayout>,
    /// The width and the ink of a letter, in ems.
    letters: HashMap<(usize, char), (f32, [f32; 4])>,
}

pub struct Letters {
    cuts: Vec<Cut>,
    shaped: Mutex<Shaped>,
}

impl Letters {
    pub fn new() -> Self {
        let cuts = theme::FONTS
            .iter()
            .map(|data| {
                let face = Face::parse(data, 0).expect("a font of the program");
                let tnum = tabular(&face);
                assert!(!tnum.is_empty(), "Inter has figures of one width");
                Cut { face, tnum }
            })
            .collect();
        Letters {
            cuts,
            shaped: Mutex::default(),
        }
    }

    pub fn glyph(&self, n: usize) -> Glyph {
        self.shaped.lock().unwrap().glyphs[n]
    }

    pub fn text(&self, n: usize) -> Text {
        self.shaped.lock().unwrap().texts[n].clone()
    }

    /// The letters of a text that leave ink, by their place in it.
    pub fn inked(&self, t: &Text) -> Vec<(usize, Glyph)> {
        let s = self.shaped.lock().unwrap();
        s.glyphs[t.first..t.first + t.count]
            .iter()
            .filter(|g| g.ink[2] > g.ink[0])
            .map(|g| (g.nth, *g))
            .collect()
    }

    /// How wide `text` was at the smallest size it was shaped in.
    pub fn narrowest(&self, text: &str) -> Option<f32> {
        let s = self.shaped.lock().unwrap();
        s.texts.iter().filter(|t| t.text.as_ref() == text).map(|t| t.width).reduce(f32::min)
    }

    /// Every text shaped so far that starts with `start` and goes on, at this size.
    pub fn longer(&self, start: &str, size: f32) -> Vec<SharedString> {
        let s = self.shaped.lock().unwrap();
        s.texts
            .iter()
            .filter(|t| t.size == size && t.text.len() > start.len() && t.text.starts_with(start))
            .map(|t| t.text.clone())
            .collect()
    }

    /// The width and the ink of `ch`, in ems.
    fn letter(&self, s: &mut Shaped, font: usize, ch: char) -> (f32, [f32; 4]) {
        *s.letters.entry((font, ch)).or_insert_with(|| self.measure(font, ch))
    }

    fn measure(&self, font: usize, ch: char) -> (f32, [f32; 4]) {
        let blank = ch.is_whitespace() || ch.is_control() || matches!(ch, '\u{200b}'..='\u{200f}' | '\u{2060}' | '\u{fe0f}');
        let mono = font >= MONO;
        let cut = &self.cuts[if mono { 0 } else { font % TNUM }];
        let em = f32::from(cut.face.units_per_em());
        // A letter Inter lacks (an emoji, a hieroglyph) comes from another font, a full em wide.
        let Some(id) = cut.face.glyph_index(ch) else {
            let w = if mono { MONO_EM } else { 1. };
            return (w, if blank { [0.; 4] } else { [0.05, -0.75, w - 0.05, 0.15] });
        };
        let id = match cut.tnum.get(&id.0) {
            Some(&t) if (TNUM..MONO).contains(&font) => ttf_parser::GlyphId(t),
            _ => id,
        };
        let own = f32::from(cut.face.glyph_hor_advance(id).unwrap_or(0)) / em;
        let w = if mono { MONO_EM } else { own };
        let ink = match cut.face.glyph_bounding_box(id) {
            Some(b) if !blank => {
                // In a monospaced font the same letter stands in the middle of its cell.
                let k = if mono { (MONO_EM / own.max(0.01)).min(1.) } else { 1. };
                let gap = if mono { (MONO_EM - own * k) / 2. } else { 0. };
                [
                    gap + f32::from(b.x_min) / em * k,
                    -f32::from(b.y_max) / em,
                    gap + f32::from(b.x_max) / em * k,
                    -f32::from(b.y_min) / em,
                ]
            }
            _ => [0.; 4],
        };
        (w, ink)
    }
}

/// The figures of one width of a font: its `tnum` feature.
fn tabular(face: &Face) -> HashMap<u16, u16> {
    let mut out = HashMap::new();
    let Some(gsub) = face.tables().gsub else { return out };
    let tag = ttf_parser::Tag::from_bytes(b"tnum");
    for feature in gsub.features.into_iter().filter(|f| f.tag == tag) {
        for lookup in feature.lookup_indices.into_iter().filter_map(|i| gsub.lookups.get(i)) {
            for table in lookup.subtables.into_iter::<SubstitutionSubtable>() {
                let SubstitutionSubtable::Single(single) = table else { continue };
                for ch in ('0'..='9').chain(['.', ',', ':', '-', '+', '%', ' ', '/']) {
                    let Some(id) = face.glyph_index(ch) else { continue };
                    let Some(at) = single.coverage().get(id) else { continue };
                    use ttf_parser::gsub::SingleSubstitution as S;
                    let to = match single {
                        S::Format1 { delta, .. } => Some(id.0.wrapping_add_signed(delta)),
                        S::Format2 { substitutes, .. } => substitutes.get(at).map(|g| g.0),
                    };
                    if let Some(to) = to {
                        out.insert(id.0, to);
                    }
                }
            }
        }
    }
    out
}

fn copy(l: &LineLayout) -> LineLayout {
    LineLayout {
        font_size: l.font_size,
        width: l.width,
        ascent: l.ascent,
        descent: l.descent,
        runs: l
            .runs
            .iter()
            .map(|r| ShapedRun {
                font_id: r.font_id,
                glyphs: r.glyphs.clone(),
            })
            .collect(),
        len: l.len,
    }
}

fn nearest(weights: &[u16], w: f32) -> usize {
    let off = |i: &usize| (f32::from(weights[*i]) - w).abs() as i32;
    (0..weights.len()).min_by_key(off).unwrap_or(0)
}

impl PlatformTextSystem for Letters {
    fn add_fonts(&self, _: Vec<Cow<'static, [u8]>>) -> anyhow::Result<()> {
        Ok(())
    }

    fn all_font_names(&self) -> Vec<String> {
        vec![theme::INTER.into(), theme::INTER_DISPLAY.into()]
    }

    fn font_id(&self, f: &Font) -> anyhow::Result<FontId> {
        let w = f.weight.0;
        let cut = match f.family.as_ref() {
            theme::INTER | theme::SYSTEM => nearest(&TEXT, w),
            theme::INTER_DISPLAY => TEXT.len() + nearest(&DISPLAY, w),
            _ => MONO,
        };
        let even = f.features.0.iter().any(|(tag, on)| tag == "tnum" && *on == 1);
        Ok(FontId(if cut < MONO && even { cut + TNUM } else { cut }))
    }

    fn font_metrics(&self, font: FontId) -> FontMetrics {
        let cut = &self.cuts[if font.0 >= MONO { 0 } else { font.0 % TNUM }];
        let f = &cut.face;
        let b = f.global_bounding_box();
        FontMetrics {
            units_per_em: f.units_per_em().into(),
            ascent: f.ascender().into(),
            descent: f.descender().into(),
            line_gap: f.line_gap().into(),
            underline_position: -100.,
            underline_thickness: 60.,
            cap_height: f.capital_height().unwrap_or(0).into(),
            x_height: f.x_height().unwrap_or(0).into(),
            bounding_box: Bounds {
                origin: point(b.x_min.into(), b.y_min.into()),
                size: size(f32::from(b.x_max - b.x_min), f32::from(b.y_max - b.y_min)),
            },
        }
    }

    fn typographic_bounds(&self, _: FontId, g: GlyphId) -> anyhow::Result<Bounds<f32>> {
        let ink = self.glyph(g.0 as usize).ink;
        Ok(Bounds {
            origin: point(ink[0], ink[1]),
            size: size(ink[2] - ink[0], ink[3] - ink[1]),
        })
    }

    fn advance(&self, font: FontId, g: GlyphId) -> anyhow::Result<Size<f32>> {
        let g = self.glyph(g.0 as usize);
        let t = self.text(g.line);
        let ch = t.text.chars().nth(g.nth).unwrap_or('m');
        let mut s = self.shaped.lock().unwrap();
        let em = self.letter(&mut s, font.0, ch).0;
        drop(s);
        Ok(size(em * self.font_metrics(font).units_per_em as f32, 0.))
    }

    fn glyph_for_char(&self, font: FontId, ch: char) -> Option<GlyphId> {
        let run = FontRun {
            len: ch.len_utf8(),
            font_id: font,
        };
        let line = self.layout_line(&ch.to_string(), px(16.), &[run]);
        line.runs.first().and_then(|r| r.glyphs.iter().next()).map(|g| g.id)
    }

    fn glyph_raster_bounds(&self, p: &RenderGlyphParams) -> anyhow::Result<Bounds<DevicePixels>> {
        let ink = self.glyph(p.glyph_id.0 as usize).ink;
        if ink[2] <= ink[0] {
            return Ok(Bounds::default());
        }
        let [l, t, r, b] = ink.map(|v| v * p.scale_factor);
        let (l, t) = (l.floor() as i32, t.floor() as i32);
        Ok(Bounds {
            origin: point(DevicePixels(l), DevicePixels(t)),
            size: size(
                DevicePixels((r.ceil() as i32 - l).max(1)),
                DevicePixels((b.ceil() as i32 - t).max(1)),
            ),
        })
    }

    fn rasterize_glyph(
        &self,
        _: &RenderGlyphParams,
        at: Bounds<DevicePixels>,
    ) -> anyhow::Result<(Size<DevicePixels>, Vec<u8>)> {
        Ok((at.size, Vec::new()))
    }

    fn layout_line(&self, text: &str, font_size: Pixels, runs: &[FontRun]) -> LineLayout {
        let em = font_size.as_f32();
        let mut s = self.shaped.lock().unwrap();
        let key = (
            text.to_owned(),
            em.to_bits(),
            runs.iter().map(|r| (r.len, r.font_id.0)).collect::<Vec<_>>(),
        );
        if let Some(l) = s.lines.get(&key) {
            return copy(l);
        }
        let line = s.texts.len();
        let first = s.glyphs.len();
        let (mut x, mut start, mut nth) = (0., 0, 0);
        let mut shaped = Vec::new();
        for run in runs {
            let end = (start + run.len).min(text.len());
            let mut glyphs = ShapedGlyphs::default();
            for (i, ch) in text[start..end].char_indices() {
                let (w, ink) = self.letter(&mut s, run.font_id.0, ch);
                glyphs.push(ShapedGlyph {
                    id: GlyphId(s.glyphs.len() as u32),
                    position: point(px(x), px(0.)),
                    index: start + i,
                    is_emoji: false,
                });
                s.glyphs.push(Glyph {
                    line,
                    nth,
                    x,
                    ink: ink.map(|v| v * em),
                });
                x += w * em;
                nth += 1;
            }
            shaped.push(ShapedRun {
                font_id: run.font_id,
                glyphs,
            });
            start = end;
        }
        s.texts.push(Text {
            text: text.to_owned().into(),
            size: em,
            width: x,
            first,
            count: nth,
        });
        let m = &self.cuts[0].face;
        let units = f32::from(m.units_per_em());
        let layout = LineLayout {
            font_size,
            width: px(x),
            ascent: font_size * (f32::from(m.ascender()) / units),
            descent: font_size * (-f32::from(m.descender()) / units),
            runs: shaped,
            len: text.len(),
        };
        s.lines.insert(key, copy(&layout));
        layout
    }

    fn recommended_rendering_mode(&self, _: FontId, _: Pixels) -> TextRenderingMode {
        TextRenderingMode::Grayscale
    }
}
