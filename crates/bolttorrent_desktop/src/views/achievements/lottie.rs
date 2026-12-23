//! A small Lottie player for the trophies: it reads the part of the format that
//! `tools/trophies/kit.py` writes and draws a frame with tiny-skia (the rasterizer GPUI already
//! brings for its SVG icons).
//!
//! That part: shape and null layers with a parent, a transform and at most one mask; groups;
//! paths that stand still or morph; flat and gradient fills and strokes; trimmed strokes.
//! `build.py` checks that a file uses nothing else, and the tests here read every bundled one.

use std::{borrow::Cow, io::Read as _};

use serde_json::Value;
use tiny_skia::{
    Color, FillRule, GradientStop, LineCap, LineJoin, LinearGradient, Mask, Paint, Path,
    PathBuilder, Pixmap, Point, RadialGradient, Shader, SpreadMode, Stroke, Transform,
};

/// Frames a second, and the frames of one loop: every trophy has the same.
pub const FPS: f32 = 60.;
pub const FRAMES: f32 = 180.;
/// A trophy unpacks to less than this; more is not one of ours.
const MAX_JSON: u64 = 4 << 20;

// ---- values over time ---------------------------------------------------------------------------

trait Mix: Clone {
    fn mix(&self, to: &Self, k: f32) -> Self;
}

impl Mix for f32 {
    fn mix(&self, to: &Self, k: f32) -> Self {
        self + (to - self) * k
    }
}

impl<const N: usize> Mix for [f32; N] {
    fn mix(&self, to: &Self, k: f32) -> Self {
        std::array::from_fn(|i| self[i].mix(&to[i], k))
    }
}

/// A path's vertices: the point, its handle in and its handle out, all absolute.
#[derive(Clone, Debug, PartialEq)]
struct Outline {
    points: Vec<[f32; 6]>,
    closed: bool,
}

impl Mix for Outline {
    fn mix(&self, to: &Self, k: f32) -> Self {
        Outline {
            points: self
                .points
                .iter()
                .zip(&to.points)
                .map(|(a, b)| a.mix(b, k))
                .collect(),
            closed: self.closed,
        }
    }
}

#[derive(Clone, Copy, Debug)]
enum Ease {
    Hold,
    Linear,
    Curve([f32; 4]),
}

#[derive(Clone, Debug)]
struct Key<T> {
    at: f32,
    value: T,
    /// How it goes to the next key.
    ease: Ease,
}

/// A value that stands still (one key) or moves between keys.
#[derive(Clone, Debug)]
struct Track<T>(Vec<Key<T>>);

impl<T: Mix> Track<T> {
    fn still(value: T) -> Self {
        Track(vec![Key {
            at: 0.,
            value,
            ease: Ease::Hold,
        }])
    }

    fn at(&self, t: f32) -> Cow<'_, T> {
        let keys = &self.0;
        // The last key at or before t.
        let i = keys.partition_point(|k| k.at <= t).saturating_sub(1);
        let a = &keys[i];
        let Some(b) = keys.get(i + 1) else {
            return Cow::Borrowed(&a.value);
        };
        let k = ((t - a.at) / (b.at - a.at)).clamp(0., 1.);
        match a.ease {
            _ if k == 0. => Cow::Borrowed(&a.value),
            Ease::Hold => Cow::Borrowed(&a.value),
            Ease::Linear => Cow::Owned(a.value.mix(&b.value, k)),
            Ease::Curve([x1, y1, x2, y2]) => {
                Cow::Owned(a.value.mix(&b.value, bezier(x1, y1, x2, y2, k)))
            }
        }
    }
}

/// The height of an easing curve at `x`. Unlike `motion::cubic_bezier` it may pass 1 (a pop).
fn bezier(x1: f32, y1: f32, x2: f32, y2: f32, x: f32) -> f32 {
    let at = |a: f32, b: f32, t: f32| {
        let u = 1. - t;
        3. * u * u * t * a + 3. * u * t * t * b + t * t * t
    };
    let (mut lo, mut hi) = (0_f32, 1_f32);
    for _ in 0..18 {
        let mid = (lo + hi) / 2.;
        if at(x1, x2, mid) < x {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    at(y1, y2, (lo + hi) / 2.)
}

// ---- the drawing ----------------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct Place {
    anchor: Track<[f32; 2]>,
    position: Track<[f32; 2]>,
    scale: Track<[f32; 2]>,
    rotation: Track<f32>,
    opacity: Track<f32>,
}

impl Place {
    fn matrix(&self, t: f32) -> Transform {
        let [px, py] = *self.position.at(t);
        let [ax, ay] = *self.anchor.at(t);
        let [sx, sy] = *self.scale.at(t);
        Transform::from_translate(px, py)
            .pre_concat(Transform::from_rotate(*self.rotation.at(t)))
            .pre_scale(sx / 100., sy / 100.)
            .pre_translate(-ax, -ay)
    }

    fn opacity(&self, t: f32) -> f32 {
        (*self.opacity.at(t) / 100.).clamp(0., 1.)
    }
}

#[derive(Clone, Debug)]
enum Ink {
    Flat(Track<[f32; 3]>),
    Gradient {
        radial: bool,
        from: Track<[f32; 2]>,
        to: Track<[f32; 2]>,
        /// (place, red, green, blue, alpha)
        stops: Vec<[f32; 5]>,
    },
}

#[derive(Clone, Debug)]
struct Line {
    width: Track<f32>,
    cap: LineCap,
    join: LineJoin,
    /// The shown part of the line, percent from its start.
    trim: Option<(Track<f32>, Track<f32>)>,
}

#[derive(Clone, Debug)]
enum Item {
    Group(Place, Vec<Item>),
    /// The paints of one group all go over the same path, the back one first.
    Draw {
        outlines: Vec<Track<Outline>>,
        coats: Vec<Coat>,
    },
}

#[derive(Clone, Debug)]
struct Coat {
    ink: Ink,
    opacity: Track<f32>,
    /// None: filled.
    line: Option<Line>,
}

#[derive(Clone, Debug)]
struct Layer {
    parent: Option<usize>,
    /// The frames it lives.
    from: f32,
    to: f32,
    place: Place,
    mask: Option<Track<Outline>>,
    items: Vec<Item>,
}

/// One trophy, ready to be drawn at any frame.
#[derive(Debug)]
pub struct Lottie {
    /// From the back to the front.
    layers: Vec<Layer>,
    size: f32,
    /// The frame that stands for it while it rests.
    pub poster: f32,
}

// ---- reading --------------------------------------------------------------------------------------

fn num(v: &Value) -> Option<f32> {
    v.as_f64().map(|x| x as f32)
}

fn nums<const N: usize>(v: &Value) -> Option<[f32; N]> {
    let a = v.as_array()?;
    let mut out = [0.; N];
    for (o, x) in out.iter_mut().zip(a) {
        *o = num(x)?;
    }
    (a.len() >= N).then_some(out)
}

/// A keyframe's value comes in a list, a still one may be bare.
fn scalar(v: &Value) -> Option<f32> {
    num(v).or_else(|| num(v.get(0)?))
}

fn outline(v: &Value) -> Option<Outline> {
    let v = v.get(0).unwrap_or(v);
    let list = |k: &str| v.get(k)?.as_array();
    let (at, i, o) = (list("v")?, list("i")?, list("o")?);
    let points = at
        .iter()
        .zip(i)
        .zip(o)
        .map(|((v, i), o)| {
            let ([x, y], [ix, iy], [ox, oy]) = (nums(v)?, nums(i)?, nums(o)?);
            Some([x, y, x + ix, y + iy, x + ox, y + oy])
        })
        .collect::<Option<Vec<_>>>()?;
    (points.len() > 1).then_some(Outline {
        points,
        closed: v.get("c")?.as_bool()?,
    })
}

fn track<T: Mix>(v: &Value, read: impl Fn(&Value) -> Option<T>) -> Option<Track<T>> {
    let k = v.get("k")?;
    if v.get("a").and_then(Value::as_i64) != Some(1) {
        return Some(Track::still(read(k)?));
    }
    let keys = k
        .as_array()?
        .iter()
        .map(|key| {
            let ease = if key.get("h").and_then(Value::as_i64) == Some(1) {
                Ease::Hold
            } else if let (Some(o), Some(i)) = (key.get("o"), key.get("i")) {
                let c = [
                    scalar(o.get("x")?)?,
                    scalar(o.get("y")?)?,
                    scalar(i.get("x")?)?,
                    scalar(i.get("y")?)?,
                ];
                if c[0] == c[1] && c[2] == c[3] {
                    Ease::Linear
                } else {
                    Ease::Curve(c)
                }
            } else {
                Ease::Hold
            };
            Some(Key {
                at: num(key.get("t")?)?,
                value: read(key.get("s")?)?,
                ease,
            })
        })
        .collect::<Option<Vec<_>>>()?;
    (!keys.is_empty()).then_some(Track(keys))
}

fn place(v: &Value) -> Option<Place> {
    Some(Place {
        anchor: track(v.get("a")?, nums)?,
        position: track(v.get("p")?, nums)?,
        scale: track(v.get("s")?, nums)?,
        rotation: track(v.get("r")?, scalar)?,
        opacity: track(v.get("o")?, scalar)?,
    })
}

fn gradient(v: &Value) -> Option<Ink> {
    let g = v.get("g")?;
    let n = g.get("p")?.as_u64()? as usize;
    let k = g.get("k")?.get("k")?.as_array()?;
    let at = |i: usize| num(k.get(i)?);
    let stops = (0..n)
        .map(|i| {
            // The alphas follow the colours, at the same places.
            let alpha = if k.len() >= n * 6 {
                at(n * 4 + i * 2 + 1)?
            } else {
                1.
            };
            Some([
                at(i * 4)?,
                at(i * 4 + 1)?,
                at(i * 4 + 2)?,
                at(i * 4 + 3)?,
                alpha,
            ])
        })
        .collect::<Option<Vec<_>>>()?;
    Some(Ink::Gradient {
        radial: v.get("t")?.as_i64()? == 2,
        from: track(v.get("s")?, nums)?,
        to: track(v.get("e")?, nums)?,
        stops,
    })
}

/// The things of one list, from the back to the front (Lottie lists the front first).
fn items(v: &Value) -> Option<Vec<Item>> {
    v.as_array()?
        .iter()
        .rev()
        .filter(|g| g.get("ty").and_then(Value::as_str) == Some("gr"))
        .map(|g| group(g.get("it")?))
        .collect()
}

fn group(it: &Value) -> Option<Item> {
    let list = it.as_array()?;
    let kind = |v: &Value| v.get("ty").and_then(Value::as_str).map(str::to_owned);
    let all = |names: &'static [&str]| {
        list.iter()
            .filter(move |v| kind(v).is_some_and(|k| names.contains(&k.as_str())))
    };
    let trim = match all(&["tm"]).next() {
        Some(tm) => Some((track(tm.get("s")?, scalar)?, track(tm.get("e")?, scalar)?)),
        None => None,
    };
    // Lottie lists the front coat first.
    let coats = all(&["fl", "gf", "st", "gs"])
        .rev()
        .map(|style| coat(style, trim.clone()))
        .collect::<Option<Vec<_>>>()?;
    if coats.is_empty() {
        return Some(Item::Group(place(all(&["tr"]).next()?)?, items(it)?));
    }
    let outlines = list
        .iter()
        .filter(|v| kind(v).as_deref() == Some("sh"))
        .map(|v| track(v.get("ks")?, outline))
        .collect::<Option<Vec<_>>>()?;
    Some(Item::Draw { outlines, coats })
}

fn coat(style: &Value, trim: Option<(Track<f32>, Track<f32>)>) -> Option<Coat> {
    let name = style.get("ty")?.as_str()?;
    let ink = if name.starts_with('g') {
        gradient(style)?
    } else {
        Ink::Flat(track(style.get("c")?, nums)?)
    };
    let line = if name == "st" || name == "gs" {
        Some(Line {
            width: track(style.get("w")?, scalar)?,
            cap: match style.get("lc")?.as_i64()? {
                1 => LineCap::Butt,
                2 => LineCap::Round,
                _ => LineCap::Square,
            },
            join: match style.get("lj")?.as_i64()? {
                1 => LineJoin::Miter,
                2 => LineJoin::Round,
                _ => LineJoin::Bevel,
            },
            trim,
        })
    } else {
        None
    };
    Some(Coat {
        ink,
        opacity: track(style.get("o")?, scalar)?,
        line,
    })
}

impl Lottie {
    /// Reads a `.tgs` file: Lottie's JSON, gzipped. None: it is not one the player knows.
    pub fn read(tgs: &[u8]) -> Option<Lottie> {
        let mut json = Vec::new();
        flate2::read::GzDecoder::new(tgs)
            .take(MAX_JSON)
            .read_to_end(&mut json)
            .ok()?;
        let doc: Value = serde_json::from_slice(&json).ok()?;
        let list = doc.get("layers")?.as_array()?;
        let count = list.len();
        // Layers point at their parent by `ind`; in our order the back one is first.
        let inds: Vec<i64> = list
            .iter()
            .rev()
            .map(|l| l.get("ind").and_then(Value::as_i64))
            .collect::<Option<_>>()?;
        let layers = list
            .iter()
            .rev()
            .map(|l| {
                let parent = match l.get("parent").and_then(Value::as_i64) {
                    Some(p) => Some(inds.iter().position(|i| *i == p)?),
                    None => None,
                };
                let mask = match l.get("masksProperties").and_then(|m| m.get(0)) {
                    Some(m) => Some(track(m.get("pt")?, outline)?),
                    None => None,
                };
                Some(Layer {
                    parent,
                    from: num(l.get("ip")?)?,
                    to: num(l.get("op")?)?,
                    place: place(l.get("ks")?)?,
                    mask,
                    items: match l.get("shapes") {
                        Some(s) => items(s)?,
                        None => Vec::new(),
                    },
                })
            })
            .collect::<Option<Vec<_>>>()?;
        // A parent chain ends: no layer is its own ancestor.
        for layer in &layers {
            let mut steps = 0;
            let mut up = layer.parent;
            while let Some(p) = up {
                steps += 1;
                if steps > count {
                    return None;
                }
                up = layers[p].parent;
            }
        }
        let poster = doc
            .get("markers")
            .and_then(|m| m.get(0)?.get("tm"))
            .and_then(num)
            .unwrap_or(0.);
        Some(Lottie {
            layers,
            size: num(doc.get("w")?)?,
            poster,
        })
    }

    /// Draws frame `t` (it wraps round the loop) on a square of `px` pixels: straight-alpha BGRA,
    /// as GPUI wants its images.
    pub fn frame(&self, t: f32, px: u32) -> Option<Vec<u8>> {
        let t = t.rem_euclid(FRAMES);
        let mut pix = Pixmap::new(px, px)?;
        let root = Transform::from_scale(px as f32 / self.size, px as f32 / self.size);
        for (i, layer) in self.layers.iter().enumerate() {
            if t < layer.from || t >= layer.to || layer.items.is_empty() {
                continue;
            }
            let opacity = layer.place.opacity(t);
            if opacity <= 0. {
                continue;
            }
            let at = root.pre_concat(self.world(i, t));
            let mask = match &layer.mask {
                Some(m) => {
                    let mut mask = Mask::new(px, px)?;
                    if let Some(path) = path(std::iter::once(m.at(t).as_ref())) {
                        mask.fill_path(&path, FillRule::Winding, true, at);
                    }
                    Some(mask)
                }
                None => None,
            };
            for item in &layer.items {
                draw(&mut pix, item, t, at, opacity, mask.as_ref());
            }
        }
        let mut bytes = pix.take();
        for p in bytes.as_chunks_mut::<4>().0 {
            let a = u32::from(p[3]);
            p.swap(0, 2);
            if a > 0 && a < 255 {
                for c in &mut p[..3] {
                    *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
                }
            }
        }
        Some(bytes)
    }

    fn world(&self, i: usize, t: f32) -> Transform {
        let own = self.layers[i].place.matrix(t);
        match self.layers[i].parent {
            Some(p) => self.world(p, t).pre_concat(own),
            None => own,
        }
    }
}

// ---- painting -------------------------------------------------------------------------------------

fn path<'a>(outlines: impl Iterator<Item = &'a Outline>) -> Option<Path> {
    let mut b = PathBuilder::new();
    for o in outlines {
        let p = &o.points;
        b.move_to(p[0][0], p[0][1]);
        let n = p.len();
        for i in 0..(if o.closed { n } else { n - 1 }) {
            let (a, c) = (&p[i], &p[(i + 1) % n]);
            if a[4..] == a[..2] && c[2..4] == c[..2] {
                b.line_to(c[0], c[1]);
            } else {
                b.cubic_to(a[4], a[5], c[2], c[3], c[0], c[1]);
            }
        }
        if o.closed {
            b.close();
        }
    }
    b.finish()
}

/// The part of the lines between two shares (0..1) of their length, each line on its own.
fn trimmed(outlines: &[Cow<'_, Outline>], from: f32, to: f32) -> Option<Path> {
    const STEPS: usize = 20;
    let mut b = PathBuilder::new();
    for o in outlines {
        let n = o.points.len();
        let mut line: Vec<(Point, f32)> =
            vec![(Point::from_xy(o.points[0][0], o.points[0][1]), 0.)];
        for i in 0..(if o.closed { n } else { n - 1 }) {
            let (a, c) = (&o.points[i], &o.points[(i + 1) % n]);
            for s in 1..=STEPS {
                let t = s as f32 / STEPS as f32;
                let u = 1. - t;
                let (w0, w1, w2, w3) = (u * u * u, 3. * u * u * t, 3. * u * t * t, t * t * t);
                let p = Point::from_xy(
                    w0 * a[0] + w1 * a[4] + w2 * c[2] + w3 * c[0],
                    w0 * a[1] + w1 * a[5] + w2 * c[3] + w3 * c[1],
                );
                let (last, len) = line[line.len() - 1];
                line.push((p, len + last.distance(p)));
            }
        }
        let total = line[line.len() - 1].1;
        let (start, end) = (from * total, to * total);
        // Nothing to show yet: a line this short would still be a dot with round ends.
        if end - start < 0.05 {
            continue;
        }
        let mut open = false;
        for w in line.windows(2) {
            let ((p, a), (q, c)) = (w[0], w[1]);
            if c <= start || a >= end || c <= a {
                continue;
            }
            let along = |d: f32| {
                let k = ((d - a) / (c - a)).clamp(0., 1.);
                (p.x + (q.x - p.x) * k, p.y + (q.y - p.y) * k)
            };
            if !open {
                let (x, y) = along(start);
                b.move_to(x, y);
                open = true;
            }
            let (x, y) = along(end);
            b.line_to(x, y);
        }
    }
    b.finish()
}

fn color(c: &[f32], alpha: f32) -> Color {
    let u = |v: f32| v.clamp(0., 1.);
    Color::from_rgba(u(c[0]), u(c[1]), u(c[2]), u(alpha)).unwrap_or(Color::TRANSPARENT)
}

fn shader(ink: &Ink, t: f32, opacity: f32) -> Option<Shader<'static>> {
    match ink {
        Ink::Flat(c) => Some(Shader::SolidColor(color(c.at(t).as_ref(), opacity))),
        Ink::Gradient {
            radial,
            from,
            to,
            stops,
        } => {
            let ([x0, y0], [x1, y1]) = (*from.at(t), *to.at(t));
            let (a, b) = (Point::from_xy(x0, y0), Point::from_xy(x1, y1));
            let stops = stops
                .iter()
                .map(|s| GradientStop::new(s[0], color(&s[1..4], s[4] * opacity)))
                .collect();
            if *radial {
                RadialGradient::new(
                    a,
                    0.,
                    a,
                    a.distance(b),
                    stops,
                    SpreadMode::Pad,
                    Transform::identity(),
                )
            } else {
                LinearGradient::new(a, b, stops, SpreadMode::Pad, Transform::identity())
            }
        }
    }
}

fn draw(pix: &mut Pixmap, item: &Item, t: f32, at: Transform, opacity: f32, mask: Option<&Mask>) {
    match item {
        Item::Group(place, items) => {
            let opacity = opacity * place.opacity(t);
            if opacity <= 0. {
                return;
            }
            let at = at.pre_concat(place.matrix(t));
            for i in items {
                draw(pix, i, t, at, opacity, mask);
            }
        }
        Item::Draw { outlines, coats } => {
            let seen = |c: &Coat| opacity * (*c.opacity.at(t) / 100.).clamp(0., 1.);
            if coats.iter().all(|c| seen(c) <= 0.) {
                return;
            }
            let now: Vec<Cow<'_, Outline>> = outlines.iter().map(|o| o.at(t)).collect();
            let Some(whole) = path(now.iter().map(|o| o.as_ref())) else {
                return;
            };
            for coat in coats {
                let opacity = seen(coat);
                if opacity <= 0. {
                    continue;
                }
                let Some(shader) = shader(&coat.ink, t, opacity) else {
                    continue;
                };
                let paint = Paint {
                    shader,
                    anti_alias: true,
                    ..Paint::default()
                };
                let Some(line) = &coat.line else {
                    pix.fill_path(&whole, &paint, FillRule::Winding, at, mask);
                    continue;
                };
                let part = match &line.trim {
                    Some((from, to)) => {
                        let (from, to) = (*from.at(t) / 100., *to.at(t) / 100.);
                        if to - from >= 0.9999 {
                            None
                        } else {
                            match trimmed(&now, from, to) {
                                Some(part) => Some(part),
                                None => continue,
                            }
                        }
                    }
                    None => None,
                };
                let stroke = Stroke {
                    width: *line.width.at(t),
                    line_cap: line.cap,
                    line_join: line.join,
                    ..Stroke::default()
                };
                pix.stroke_path(part.as_ref().unwrap_or(&whole), &paint, &stroke, at, mask);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_track_holds_glides_and_eases() {
        let track = Track(vec![
            Key {
                at: 0.,
                value: 0_f32,
                ease: Ease::Hold,
            },
            Key {
                at: 10.,
                value: 10.,
                ease: Ease::Linear,
            },
            Key {
                at: 20.,
                value: 20.,
                ease: Ease::Curve([0.3, 1.5, 0.6, 1.]),
            },
            Key {
                at: 30.,
                value: 30.,
                ease: Ease::Hold,
            },
        ]);
        assert_eq!(*track.at(-5.), 0.);
        assert_eq!(*track.at(9.9), 0., "a held key waits for the next one");
        assert_eq!(*track.at(15.), 15.);
        assert!(*track.at(26.) > 30., "a pop passes its mark");
        assert_eq!(*track.at(99.), 30.);
    }

    #[test]
    fn a_trimmed_line_is_as_long_as_asked() {
        let line = Cow::Owned(Outline {
            points: vec![
                [0., 0., 0., 0., 0., 0.],
                [100., 0., 100., 0., 100., 0.],
                [100., 100., 100., 100., 100., 100.],
            ],
            closed: false,
        });
        let b = trimmed(std::slice::from_ref(&line), 0.25, 0.75)
            .unwrap()
            .bounds();
        assert!((b.left() - 50.).abs() < 0.01 && (b.right() - 100.).abs() < 0.01);
        assert!((b.bottom() - 50.).abs() < 0.01);
        assert!(trimmed(std::slice::from_ref(&line), 0.5, 0.5).is_none());
    }

    #[test]
    fn what_is_not_a_trophy_is_refused() {
        assert!(Lottie::read(b"not gzip").is_none());
        let pack = |s: &str| {
            use std::io::Write as _;
            let mut e = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
            e.write_all(s.as_bytes()).unwrap();
            e.finish().unwrap()
        };
        assert!(Lottie::read(&pack("{}")).is_none());
        // Two layers that are each other's parent would never end.
        let place = r#""ks":{"a":{"a":0,"k":[0,0]},"p":{"a":0,"k":[0,0]},"s":{"a":0,"k":[100,100]},"r":{"a":0,"k":0},"o":{"a":0,"k":100}}"#;
        let ring = format!(
            r#"{{"w":512,"layers":[{{"ind":1,"parent":2,"ip":0,"op":180,{place}}},{{"ind":2,"parent":1,"ip":0,"op":180,{place}}}]}}"#
        );
        assert!(Lottie::read(&pack(&ring)).is_none());
    }
}
