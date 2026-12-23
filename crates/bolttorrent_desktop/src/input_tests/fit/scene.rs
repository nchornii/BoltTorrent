//! What a window painted, read back from its scene: each text with the place of every line of it
//! and what of it is cut off, each filled or framed box, each icon. The window needs to know
//! nothing of this: a text is found because it is painted, whoever painted it.

use std::{
    borrow::Cow,
    cell::RefCell,
    collections::{BTreeMap, HashMap},
    rc::Rc,
    sync::{Arc, Mutex},
};

use gpui_kit::{
    AtlasKey, AtlasTextureId, AtlasTile, Bounds, DevicePixels, Pixels, PlatformAtlas,
    PlatformHeadlessRenderer, ScaledPixels, Scene, SharedString, Size, TileId, point, px,
};

use super::letters::{Glyph, Letters, Text};

/// Tiles from here on are icons, by their number in `Tiles::icons`.
const ICON: u32 = 1 << 31;

/// Rounding in the layout and in the paint: less than this is not a fault.
pub const SLACK: f32 = 1.;

/// A rectangle in the window's own pixels.
#[derive(Clone, Copy, Default, PartialEq)]
pub struct Rect {
    pub l: f32,
    pub t: f32,
    pub r: f32,
    pub b: f32,
}

impl std::fmt::Debug for Rect {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let Rect { l, t, r, b } = self;
        write!(f, "x {l:.0}–{r:.0}, y {t:.0}–{b:.0}")
    }
}

impl From<Bounds<Pixels>> for Rect {
    fn from(b: Bounds<Pixels>) -> Rect {
        Rect {
            l: b.left().as_f32(),
            t: b.top().as_f32(),
            r: b.right().as_f32(),
            b: b.bottom().as_f32(),
        }
    }
}

impl Rect {
    fn of(b: Bounds<ScaledPixels>, scale: f32) -> Rect {
        let v = |p: ScaledPixels| p.as_f32() / scale;
        Rect {
            l: v(b.left()),
            t: v(b.top()),
            r: v(b.right()),
            b: v(b.bottom()),
        }
    }

    pub fn w(&self) -> f32 {
        self.r - self.l
    }

    pub fn h(&self) -> f32 {
        self.b - self.t
    }

    pub fn middle(&self) -> gpui_kit::Point<Pixels> {
        point(px((self.l + self.r) / 2.), px((self.t + self.b) / 2.))
    }

    pub fn and(&self, o: &Rect) -> Rect {
        Rect {
            l: self.l.max(o.l),
            t: self.t.max(o.t),
            r: self.r.min(o.r),
            b: self.b.min(o.b),
        }
    }

    pub fn or(&self, o: &Rect) -> Rect {
        Rect {
            l: self.l.min(o.l),
            t: self.t.min(o.t),
            r: self.r.max(o.r),
            b: self.b.max(o.b),
        }
    }

    /// They share more than a hairline.
    pub fn over(&self, o: &Rect) -> bool {
        let x = self.and(o);
        x.w() > SLACK && x.h() > SLACK
    }

    pub fn holds(&self, o: &Rect) -> bool {
        self.l <= o.l + SLACK && self.t <= o.t + SLACK && self.r + SLACK >= o.r && self.b + SLACK >= o.b
    }
}

/// One line of a painted text: the ink of its letters.
#[derive(Clone, Debug)]
pub struct Row {
    pub at: Rect,
    /// The part of the window it may be seen in.
    pub clip: Rect,
}

/// How a text is cut off.
#[derive(Clone, Debug, PartialEq)]
pub enum Cut {
    /// Letters are missing at a side: how many pixels of the line do not show.
    Side(f32),
    /// Lines of it, or a part of one, are missing above or below: `scroll` may bring them.
    Height,
}

/// A text the window painted.
#[derive(Clone, Debug)]
pub struct Shown {
    pub text: SharedString,
    pub size: f32,
    /// How wide it is in one line.
    pub width: f32,
    pub order: u32,
    pub rows: Vec<Row>,
    pub cut: Option<Cut>,
    pub alpha: f32,
}

/// A filled or framed box.
#[derive(Clone, Debug)]
pub struct Panel {
    pub order: u32,
    /// Where it is, and what of it shows.
    pub at: Rect,
    pub seen: Rect,
    /// How much of what lies under it does not show through.
    pub fill: f32,
}

#[derive(Clone, Debug)]
pub struct Icon {
    pub name: SharedString,
    pub order: u32,
    pub at: Rect,
    pub clip: Rect,
    /// How many pixels of it are cut off at a side.
    pub cut: f32,
}

#[derive(Clone, Debug, Default)]
pub struct Frame {
    pub size: (f32, f32),
    pub texts: Vec<Shown>,
    pub panels: Vec<Panel>,
    pub icons: Vec<Icon>,
}

impl Frame {
    /// The same for two windows that show the same texts in the same places.
    pub fn print(&self) -> u64 {
        use std::hash::{Hash as _, Hasher as _};
        let mut h = std::hash::DefaultHasher::new();
        for t in &self.texts {
            t.text.hash(&mut h);
            t.rows.iter().for_each(|r| [r.at.l, r.at.t].map(|v| v as i32).hash(&mut h));
        }
        h.finish()
    }

    /// What it shows, for one who looks into a failure.
    pub fn tell(&self) {
        for t in &self.texts {
            println!("  «{}», {:?} of {:?}, {} px, layer {}", t.text, t.rows[0].at, t.rows[0].clip, t.size, t.order);
        }
        for i in &self.icons {
            println!("  {}, {:?}, layer {}", i.name, i.at, i.order);
        }
        for p in &self.panels {
            println!("  a box, {:?}, {:.0} % solid, layer {}", p.seen, p.fill * 100., p.order);
        }
    }

    /// The shade a dialog puts over the whole window.
    pub fn veil(&self) -> Option<&Panel> {
        let (w, h) = self.size;
        let whole = Rect { l: 0., t: 0., r: w, b: h };
        // The lowest one is the window's own ground.
        let ground = self.panels.iter().map(|p| p.order).min()?;
        self.panels
            .iter()
            .filter(|p| p.order > ground && p.fill > 0.05 && p.seen.holds(&whole))
            .max_by_key(|p| p.order)
    }

    /// Without what lies under a dialog or a panel that came over it: nobody reads that, and it is
    /// looked at without one.
    fn on_top(mut self) -> Frame {
        if let Some(veil) = self.veil().map(|p| p.order) {
            self.texts.retain(|t| t.order > veil);
            self.icons.retain(|i| i.order > veil);
            self.panels.retain(|p| p.order > veil);
        }
        let lids: Vec<(u32, Rect)> = (self.panels.iter())
            .filter(|p| p.fill > 0.9 && p.seen.w() > 100. && p.seen.h() > 40.)
            .map(|p| (p.order, p.seen))
            .collect();
        let open = |order: u32, at: &Rect| !lids.iter().any(|(o, lid)| *o > order && lid.holds(at));
        self.texts.retain(|t| open(t.order, &t.rows[0].at));
        self.icons.retain(|i| open(i.order, &i.at));
        self
    }
}

/// Gives a tile to everything painted, and remembers what it was.
#[derive(Default)]
struct Tiles {
    icons: Mutex<Vec<SharedString>>,
}

impl PlatformAtlas for Tiles {
    fn get_or_insert_with<'a>(
        &self,
        key: AtlasKey,
        build: &mut dyn FnMut() -> anyhow::Result<Option<(Size<DevicePixels>, Cow<'a, [u8]>)>>,
    ) -> anyhow::Result<Option<AtlasTile>> {
        let (id, size) = match &key {
            AtlasKey::Glyph(p) => {
                let Some((size, _)) = build()? else { return Ok(None) };
                (p.glyph_id.0, size)
            }
            AtlasKey::Svg(p) => {
                let mut icons = self.icons.lock().unwrap();
                icons.push(p.path.clone());
                (ICON + icons.len() as u32 - 1, p.size)
            }
            AtlasKey::Image(_) => {
                let Some((size, _)) = build()? else { return Ok(None) };
                (u32::MAX, size)
            }
        };
        Ok(Some(AtlasTile {
            texture_id: AtlasTextureId {
                index: 0,
                kind: key.texture_kind(),
            },
            tile_id: TileId(id),
            padding: 0,
            bounds: Bounds {
                origin: point(DevicePixels(0), DevicePixels(0)),
                size,
            },
        }))
    }

    fn remove(&self, _: &AtlasKey) {}

    fn remove_where(&self, _: &mut dyn FnMut(&AtlasKey) -> bool) {}

    fn texture_bytes(&self, _: AtlasTextureId) -> usize {
        0
    }

    fn take_glyphs_invalidated(&self) -> bool {
        false
    }
}

/// The renderer of the test windows: instead of drawing a frame it notes what is in it.
#[derive(Clone)]
pub struct Reader {
    letters: Arc<Letters>,
    tiles: Arc<Tiles>,
    /// The frame asked for last.
    pub frame: Rc<RefCell<Frame>>,
}

impl Reader {
    pub fn new(letters: Arc<Letters>) -> Self {
        Reader {
            letters,
            tiles: Arc::default(),
            frame: Rc::default(),
        }
    }

    fn read(&self, scene: &Scene, scale: f32) -> Frame {
        let rect = |b| Rect::of(b, scale);
        let mut frame = Frame::default();
        // Where the pieces of a box are kept: by its corners as they were painted, and its colour.
        let mut boxes: HashMap<[u32; 8], usize> = HashMap::new();
        for q in &scene.quads {
            let fill = q.background.as_solid().map_or(1., |c| c.a);
            let w = q.border_widths;
            let framed = q.border_color.a > 0.05
                && [w.top, w.right, w.bottom, w.left].iter().any(|v| v.as_f32() > 0.);
            if fill < 0.02 && !framed {
                continue;
            }
            let at = rect(q.bounds);
            let seen = at.and(&rect(q.content_mask.bounds));
            // GPUI paints a box with round corners in pieces: the sides, then the middle. A piece with
            // no letters under it may be a layer lower than the rest, so the box is where its
            // highest piece is: its sides alone would be a box under the very text it covers.
            let c = q.background.as_solid().unwrap_or_default();
            let key = [at.l, at.t, at.r, at.b, c.h, c.s, c.l, c.a].map(f32::to_bits);
            let near = boxes.get(&key).map(|&i| &mut frame.panels[i]);
            match near.filter(|p| p.fill == fill && p.order + 1 >= q.order) {
                Some(p) => {
                    p.seen = p.seen.or(&seen);
                    p.order = p.order.max(q.order);
                }
                None => {
                    boxes.insert(key, frame.panels.len());
                    frame.panels.push(Panel {
                        order: q.order,
                        at,
                        seen,
                        fill,
                    });
                }
            }
        }
        // The letters of one painted text come one after another, in their order (GPUI paints a
        // text as a layer of its own).
        let mut runs: Vec<Vec<Letter>> = Vec::new();
        for s in &scene.monochrome_sprites {
            let id = s.tile.tile_id.0;
            let (at, clip) = (rect(s.bounds), rect(s.content_mask.bounds));
            if id >= ICON {
                if s.color.a > 0.05 {
                    let name = self.tiles.icons.lock().unwrap().get((id - ICON) as usize).cloned();
                    frame.icons.push(Icon {
                        name: name.unwrap_or_default(),
                        order: s.order,
                        at: at.and(&clip),
                        clip,
                        cut: (clip.l - at.l).max(at.r - clip.r),
                    });
                }
                continue;
            }
            let g = self.letters.glyph(id as usize);
            let same = runs
                .last()
                .and_then(|r| r.last())
                .is_some_and(|p| p.g.line == g.line && p.order == s.order && p.g.nth < g.nth);
            if !same {
                runs.push(Vec::new());
            }
            runs.last_mut().unwrap().push(Letter {
                g,
                order: s.order,
                at,
                clip,
                alpha: s.color.a,
            });
        }
        // A text painted twice in one place, each time a part of it (light over the filled part of
        // a bar, dark over the rest), is seen whole.
        let mut whole: Vec<Vec<Letter>> = Vec::new();
        for run in runs {
            let twin = whole.iter_mut().rev().find(|w| {
                let (a, b) = (&w[0], &run[0]);
                a.g.line == b.g.line
                    && (a.start() - b.start()).abs() < SLACK
                    && (a.base() - b.base()).abs() < SLACK
                    && a.clip.l <= b.clip.r + SLACK
                    && b.clip.l <= a.clip.r + SLACK
            });
            match twin {
                Some(twin) => {
                    let clip = twin[0].clip.or(&run[0].clip);
                    twin.extend(run);
                    twin.iter_mut().for_each(|l| l.clip = clip);
                    twin.sort_by_key(|l| l.g.nth);
                }
                None => whole.push(run),
            }
        }
        for run in &whole {
            self.finish(run, &mut frame);
        }
        frame
    }

    /// The letters of one text, put together.
    fn finish(&self, run: &[Letter], frame: &mut Frame) {
        let first = &run[0];
        let text = self.letters.text(first.g.line);
        // Lines of a wrapped text, by the height of their baseline.
        let mut rows: BTreeMap<i32, Vec<&Letter>> = BTreeMap::new();
        for l in run {
            rows.entry((l.base() * 2.).round() as i32).or_default().push(l);
        }
        let mut lines: Vec<Vec<&Letter>> = Vec::new();
        let mut last: Option<i32> = None;
        for (y, row) in rows {
            match last {
                // Half a pixel of rounding is the same line.
                Some(p) if (y - p).abs() <= 2 => lines.last_mut().unwrap().extend(row),
                _ => lines.push(row),
            }
            last = Some(y);
        }
        frame.texts.push(Shown {
            cut: self.cut(&text, &lines),
            alpha: run.iter().map(|l| l.alpha).fold(0., f32::max),
            order: first.order,
            size: text.size,
            width: text.width,
            text: text.text,
            rows: lines
                .iter()
                .map(|row| Row {
                    at: row
                        .iter()
                        .map(|l| l.at.and(&l.clip))
                        .reduce(|a, b| a.or(&b))
                        .unwrap(),
                    clip: row[0].clip,
                })
                .collect(),
        });
    }

    fn cut(&self, text: &Text, rows: &[Vec<&Letter>]) -> Option<Cut> {
        let mut side = 0_f32;
        let mut height = false;
        for l in rows.iter().flatten() {
            side = side.max(l.clip.l - l.at.l).max(l.at.r - l.clip.r);
            height |= l.at.t + SLACK < l.clip.t || l.at.b > l.clip.b + SLACK;
        }
        let seen: Vec<usize> = rows.iter().flatten().map(|l| l.g.nth).collect();
        // The first letter that does not show would have begun in sight: its line was wrapped
        // there, be it in the middle of a word (an address), and the next one is hidden.
        let mut wrapped = false;
        // The same above the first letter that shows: the line before it is hidden by the top edge.
        let first = rows.iter().flatten().min_by_key(|l| l.g.nth);
        let above = first.is_some_and(|l| {
            let prev = self.letters.inked(text).into_iter().rfind(|(nth, _)| *nth < l.g.nth);
            prev.is_some_and(|(_, g)| {
                l.start() + g.x + g.ink[2] > l.clip.l + 0.5 && l.base() - text.size * 2. < l.clip.t
            })
        });
        for (nth, g) in self.letters.inked(text) {
            if seen.contains(&nth) {
                continue;
            }
            // Where it would stand on the line of the letter before it (or after it).
            let near = |l: &&&Letter| l.g.nth.abs_diff(nth);
            let before = rows.iter().flatten().filter(|l| l.g.nth < nth).min_by_key(near);
            let after = rows.iter().flatten().filter(|l| l.g.nth > nth).min_by_key(near);
            let Some(l) = before.or(after) else { continue };
            if above && before.is_none() {
                height = true;
                continue;
            }
            let x = l.start() + g.x;
            let (l0, r0) = (x + g.ink[0], x + g.ink[2]);
            let past = (l.clip.l - l0).max(r0 - l.clip.r);
            if past <= SLACK {
                // On another line of the text, which does not show.
                height = true;
                continue;
            }
            // Past the side; or a word that went to the next line, and that line does not show.
            let word = text.text.chars().nth(nth.saturating_sub(1)).is_some_and(char::is_whitespace)
                || self.word_starts_past(text, nth, l);
            let next = l.base() + text.size * 1.2;
            wrapped |= after.is_none() && l0 < l.clip.r - 0.5;
            if (word || wrapped) && after.is_none() && next > l.clip.b {
                height = true;
            } else {
                side = side.max(past);
            }
        }
        if side > SLACK {
            Some(Cut::Side(side))
        } else {
            height.then_some(Cut::Height)
        }
    }

    /// The word of letter `nth` starts where the line of `l` has ended already: it was wrapped.
    fn word_starts_past(&self, text: &Text, nth: usize, l: &Letter) -> bool {
        let chars: Vec<char> = text.text.chars().collect();
        let start = chars[..nth].iter().rposition(|c| c.is_whitespace()).map_or(0, |i| i + 1);
        start > l.g.nth
    }
}

struct Letter {
    g: Glyph,
    order: u32,
    at: Rect,
    clip: Rect,
    alpha: f32,
}

impl Letter {
    /// The height of its baseline.
    fn base(&self) -> f32 {
        self.at.t - self.g.ink[1]
    }

    /// Where its line would start, were the text not wrapped.
    fn start(&self) -> f32 {
        self.at.l - self.g.ink[0] - self.g.x
    }
}

impl PlatformHeadlessRenderer for Reader {
    fn render_scene_to_image(
        &mut self,
        scene: &Scene,
        size: Size<DevicePixels>,
    ) -> anyhow::Result<image::RgbaImage> {
        // The test platform's windows have two pixels for one.
        let scale = 2.;
        let mut frame = self.read(scene, scale);
        frame.size = (size.width.0 as f32 / scale, size.height.0 as f32 / scale);
        *self.frame.borrow_mut() = frame.on_top();
        Ok(image::RgbaImage::new(1, 1))
    }

    fn render_scene(&mut self, _: &Scene, _: Size<DevicePixels>) -> anyhow::Result<()> {
        Ok(())
    }

    fn sprite_atlas(&self) -> Arc<dyn PlatformAtlas> {
        self.tiles.clone()
    }
}
