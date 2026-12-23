//! Tablo's instruments, painted on canvases as solid shapes: piece bars whose present pieces
//! merge into runs, the road of copies, meters and a table's small charts.
//!
//! Every edge lands on a whole device pixel ([`Snap`]), so at 125 % a 6 px bar is a crisp
//! 7 or 8 device pixels instead of a soft, smeared one; only the rounded ends are antialiased.
//!
//! New pieces do not flash: they arrive all the time while a torrent downloads, and the
//! flashes kept every downloading row blinking (the owner, 2026-12-11).

use gpui_kit::{
    Bounds, Canvas, Corners, Div, Hsla, Pixels, Styled as _, Window, canvas, fill, point, px,
};

use crate::{
    miles::{Place, Rank},
    theme::{self, Palette},
};

// ---- device pixels ----------------------------------------------------------------------------

/// `len` logical px rounded to whole device pixels at `scale`, at least two of them, so a
/// column and its gap always fit.
pub fn whole_px(len: f32, scale: f32) -> f32 {
    (len * scale).round().max(2.) / scale
}

/// Puts the edges of what one canvas paints on whole device pixels.
#[derive(Clone, Copy, Debug)]
pub struct Snap {
    s: f32,
}

impl Snap {
    pub fn new(window: &Window) -> Self {
        Snap {
            s: window.scale_factor().max(0.5),
        }
    }

    /// The device-pixel edge nearest to `v` (logical px).
    pub fn edge(self, v: f32) -> f32 {
        (v * self.s).round() / self.s
    }

    /// One device pixel, in logical px.
    pub fn one(self) -> f32 {
        1. / self.s
    }

    /// Paints the box `x0..x1 × y0..y1` (window coordinates) with its edges on device pixels,
    /// never thinner than one; `r` rounds its corners (top left, top right, bottom right,
    /// bottom left), each at most half the box.
    pub fn rect(self, window: &mut Window, [x0, y0, x1, y1]: [f32; 4], r: [f32; 4], c: Hsla) {
        if c.a <= 0.001 {
            return;
        }
        let (x0, y0) = (self.edge(x0), self.edge(y0));
        let x1 = self.edge(x1).max(x0 + self.one());
        let y1 = self.edge(y1).max(y0 + self.one());
        let half = (x1 - x0).min(y1 - y0) / 2.;
        let k = |v: f32| px(v.clamp(0., half));
        window.paint_quad(
            fill(
                Bounds::from_corners(point(px(x0), px(y0)), point(px(x1), px(y1))),
                c,
            )
            .corner_radii(Corners {
                top_left: k(r[0]),
                top_right: k(r[1]),
                bottom_right: k(r[2]),
                bottom_left: k(r[3]),
            }),
        );
    }
}

/// The corners of a run inside a rounded track: rounded only where it meets the track's ends.
fn ends(left: bool, right: bool, r: f32) -> [f32; 4] {
    let (l, rr) = (if left { r } else { 0. }, if right { r } else { 0. });
    [l, rr, rr, l]
}

// ---- piece cells -------------------------------------------------------------------------------

/// What a bar shows per cell, 0..1: how much of the cell's pieces we have.
pub fn cells_of(haves: &crate::api::Haves, n: usize) -> Vec<f32> {
    let pieces = haves.pieces as usize;
    if pieces == 0 || n == 0 {
        return vec![0.; n];
    }
    (0..n)
        .map(|i| {
            let a = i * pieces / n;
            let b = ((i + 1) * pieces / n).max(a + 1).min(pieces);
            let have = (a..b).filter(|&p| haves.has(p as u32)).count();
            have as f32 / (b - a) as f32
        })
        .collect()
}

/// Cells for a torrent whose map is not loaded: the share `frac` lit from the left.
pub fn cells_from_left(frac: f32, n: usize) -> Vec<f32> {
    let lit = frac.clamp(0., 1.) * n as f32;
    (0..n).map(|i| (lit - i as f32).clamp(0., 1.)).collect()
}

/// Neighbours that are equal, merged: `(start, end, value)` with `end` exclusive.
pub fn runs<T: Copy + PartialEq>(cells: &[T]) -> Vec<(usize, usize, T)> {
    let mut out: Vec<(usize, usize, T)> = Vec::new();
    for (i, &v) in cells.iter().enumerate() {
        match out.last_mut() {
            Some(run) if run.2 == v => run.1 = i + 1,
            _ => out.push((i, i + 1, v)),
        }
    }
    out
}

// ---- piece bars ------------------------------------------------------------------------------

/// How a piece bar looks.
#[derive(Clone, Copy, Debug)]
pub struct BarStyle {
    /// Lines the cells wrap into, top to bottom, like a page (the inspector, the details).
    pub lines: usize,
    /// Height of a line and the air between two.
    pub line_h: f32,
    pub gap: f32,
    pub on: Hsla,
    pub miss: Hsla,
}

impl BarStyle {
    /// One line `h` high.
    pub fn line(h: f32, on: Hsla, miss: Hsla) -> Self {
        BarStyle {
            lines: 1,
            line_h: h,
            gap: 0.,
            on,
            miss,
        }
    }

    pub fn height(&self) -> f32 {
        let n = self.lines.max(1) as f32;
        n * self.line_h + (n - 1.) * self.gap
    }
}

/// The radius of a track `h` high: round ends, but no rounder than 3 px.
fn track_r(h: f32) -> f32 {
    (h / 2.).min(3.)
}

/// A bar of the pieces we have: `cells` (0..1 each, see [`cells_of`]) left to right, wrapped
/// into `st.lines` lines. Present cells merge into solid runs over the track of missing ones;
/// cells partly here make a dimmer run. The width comes from the layout.
pub fn piece_bar(cells: Vec<f32>, st: BarStyle) -> Canvas<()> {
    let n = cells.len();
    // The colour of every cell; `None` leaves the track showing.
    let colors: Vec<Option<Hsla>> = cells
        .iter()
        .map(|&share| {
            if share <= 0. {
                None
            } else if share < 0.5 {
                // Some of the cell's pieces are here: a dimmer run, so a torrent that fetches
                // pieces all over still shows how far it got.
                Some(st.on.opacity(st.on.a * 0.42))
            } else {
                Some(st.on)
            }
        })
        .collect();
    let height = st.height();
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window, _| {
            let snap = Snap::new(window);
            let (left, w) = (bounds.origin.x.as_f32(), bounds.size.width.as_f32());
            let lines = st.lines.max(1);
            let r = track_r(st.line_h);
            for k in 0..lines {
                let (a, b) = (k * n / lines, (k + 1) * n / lines);
                let m = (b - a).max(1) as f32;
                let y0 = bounds.origin.y.as_f32() + k as f32 * (st.line_h + st.gap);
                let y1 = y0 + st.line_h;
                snap.rect(window, [left, y0, left + w, y1], [r; 4], st.miss);
                let x = |i: usize| left + i as f32 * w / m;
                for (i0, i1, c) in runs(&colors[a..b]) {
                    let Some(c) = c else { continue };
                    let round = ends(i0 == 0, i1 == b - a, r);
                    snap.rect(window, [x(i0), y0, x(i1), y1], round, c);
                }
            }
        },
    )
    .h(px(height))
    .flex_shrink_0()
}

// ---- segments and meters -----------------------------------------------------------------------

/// Segments side by side, `gap` apart, each a rounded track `h` high lit from the left by its
/// share in `fracs`. The width comes from the layout.
pub fn segments(fracs: Vec<f32>, gap: f32, h: f32, on: Hsla, miss: Hsla) -> Canvas<()> {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window, _| {
            let snap = Snap::new(window);
            let n = fracs.len().max(1) as f32;
            let (left, y0) = (bounds.origin.x.as_f32(), bounds.origin.y.as_f32());
            let seg = (bounds.size.width.as_f32() - gap * (n - 1.)) / n;
            let r = track_r(h);
            for (k, f) in fracs.iter().enumerate() {
                let x0 = left + k as f32 * (seg + gap);
                let x1 = x0 + seg;
                snap.rect(window, [x0, y0, x1, y0 + h], [r; 4], miss);
                let f = f.clamp(0., 1.);
                if f > 0. {
                    let full = f >= 0.999;
                    let end = if full { x1 } else { x0 + seg * f };
                    snap.rect(window, [x0, y0, end, y0 + h], ends(true, full, r), on);
                }
            }
        },
    )
    .h(px(h))
    .flex_shrink_0()
}

/// One track lit from the left by `frac`.
pub fn meter(frac: f32, h: f32, on: Hsla, miss: Hsla) -> Canvas<()> {
    segments(vec![frac], 0., h, on, miss)
}

// ---- the road of copies («Вехи») ---------------------------------------------------------------

/// Between two steps.
pub const STEP_GAP: f32 = 3.;
/// A road narrower than this shows the step being walked alone.
const PIPS_MIN: f32 = 52.;

/// The road to the next milestone, `h` high: the step being walked, lit by how far it is, with
/// the other steps of its tenfold beside it, `pip` wide each: those behind in a softer ink, those
/// ahead empty. Every tenfold has three (10, 20, 50), so the road never fills up for good. The
/// width comes from the layout.
pub fn road(at: &Place, pip: f32, h: f32, p: &Palette) -> Canvas<()> {
    let (behind, ahead) = at.beside();
    let (behind, ahead, share) = (behind.len(), ahead.len(), at.share);
    let (on, past, miss) = (p.text, ink_soft(p), p.piece_miss);
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window, _| {
            let snap = Snap::new(window);
            let (left, y0) = (bounds.origin.x.as_f32(), bounds.origin.y.as_f32());
            let w = bounds.size.width.as_f32();
            let (behind, ahead) = if w < PIPS_MIN { (0, 0) } else { (behind, ahead) };
            let r = track_r(h);
            let step = pip + STEP_GAP;
            let mut pip_at = |x: f32, c: Hsla| {
                snap.rect(window, [x, y0, x + pip, y0 + h], [r; 4], c);
            };
            for k in 0..behind {
                pip_at(left + k as f32 * step, past);
            }
            for k in 0..ahead {
                pip_at(left + w - pip - k as f32 * step, miss);
            }
            let x0 = left + behind as f32 * step;
            let x1 = left + w - ahead as f32 * step;
            snap.rect(window, [x0, y0, x1, y0 + h], [r; 4], miss);
            if share > 0. {
                // The first steps of a long way are seen too.
                let end = (x0 + (x1 - x0) * share).max(x0 + 2.);
                snap.rect(window, [x0, y0, end, y0 + h], ends(true, share >= 0.999, r), on);
            }
        },
    )
    .h(px(h))
    .flex_shrink_0()
}

/// The mark of a rank: solid once it is reached, a line while it is ahead.
pub fn rank_mark(rank: Rank, reached: bool, color: Hsla) -> Div {
    theme::svg_icon_as(rank.icon(), 16., color, reached)
}

/// The softer ink of the steps already passed.
pub fn ink_soft(p: &crate::theme::Palette) -> Hsla {
    p.text.opacity(if p.dark { 0.30 } else { 0.34 })
}

// ---- columns -----------------------------------------------------------------------------------

/// Where cell `i` of `n` spans in a box from `left`, `len` long: each edge on the device pixel
/// nearest to its share of the box (so a long row fills the box exactly, its cells differing
/// by a pixel at most), `gap` device pixels cut off its far end.
pub fn span(snap: Snap, left: f32, len: f32, i: usize, n: usize, gap: f32) -> (f32, f32) {
    let n = n.max(1) as f32;
    let x0 = snap.edge(left + i as f32 * len / n);
    let x1 = snap.edge(left + (i as f32 + 1.) * len / n) - gap * snap.one();
    (x0, x1.max(x0 + snap.one()))
}

/// A small chart in a table's cell: bars from the box's left edge, `heights` 0..1 each, all in
/// one ink; where there is nothing, a dash on the line keeps the place. The size comes from the
/// layout.
pub fn spark(heights: Vec<f32>, on: Hsla, rest: Hsla) -> Canvas<()> {
    canvas(
        |_, _, _| {},
        move |bounds: Bounds<Pixels>, (), window, _| {
            let snap = Snap::new(window);
            let (w, h) = (bounds.size.width.as_f32(), bounds.size.height.as_f32());
            let (left, bottom) = (bounds.origin.x.as_f32(), bounds.origin.y.as_f32() + h);
            // Whole device pixels: the bars are alike and as far apart as a pixel or two.
            let pitch = (w / snap.one() / heights.len().max(1) as f32).floor().max(2.);
            let gap = if pitch >= 5. { 2. } else { 1. };
            for (i, v) in heights.iter().enumerate() {
                let x0 = snap.edge(left) + i as f32 * pitch * snap.one();
                let x1 = x0 + (pitch - gap) * snap.one();
                let (tall, c) = if *v > 0. { ((v * h).max(2.), on) } else { (1., rest) };
                snap.rect(window, [x0, bottom - tall, x1, bottom], [1., 1., 0., 0.], c);
            }
        },
    )
    .flex_shrink_0()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::api::Haves;

    #[test]
    fn lengths_snap_to_whole_device_pixels() {
        // 6.3 px at 125 % would be 7.875 device px: the columns take 8.
        assert!((whole_px(6.3, 1.25) * 1.25 - 8.).abs() < 1e-4);
        assert!((whole_px(7., 1.) - 7.).abs() < 1e-4);
        // Never under two pixels, so a column and a gap always fit.
        assert!((whole_px(0.5, 1.) - 2.).abs() < 1e-4);
    }

    #[test]
    fn cells_average_their_pieces() {
        // Pieces 0..8 of 8: the first four present.
        let h = Haves {
            bits: vec![0xf0],
            pieces: 8,
        };
        assert_eq!(cells_of(&h, 4), vec![1., 1., 0., 0.]);
        assert_eq!(cells_of(&h, 2), vec![1., 0.]);
        // More cells than pieces: every cell still maps to a piece.
        let c = cells_of(&h, 16);
        assert_eq!(c.len(), 16);
        assert!(c[..8].iter().all(|&v| v == 1.));
    }

    #[test]
    fn cells_from_the_left_split_the_last_one() {
        assert_eq!(cells_from_left(0.5, 4), vec![1., 1., 0., 0.]);
        let c = cells_from_left(0.3, 10);
        assert_eq!(c[2], 1.);
        assert!(c[3] < 0.01);
    }

    #[test]
    fn neighbouring_pieces_merge_into_runs() {
        let have = [1, 1, 0, 0, 0, 1, 2, 2, 1];
        assert_eq!(
            runs(&have),
            vec![(0, 2, 1), (2, 5, 0), (5, 6, 1), (6, 8, 2), (8, 9, 1)]
        );
        assert_eq!(runs::<u8>(&[]), vec![]);
        assert_eq!(runs(&[7; 5]), vec![(0, 5, 7)]);
    }

    #[test]
    fn a_whole_map_is_one_run() {
        let h = Haves {
            bits: vec![0xff, 0xff],
            pieces: 16,
        };
        let cells = cells_of(&h, 40);
        let lit: Vec<bool> = cells.iter().map(|&c| c >= 0.5).collect();
        assert_eq!(runs(&lit), vec![(0, 40, true)]);
    }

    #[test]
    fn spans_fill_the_box_on_whole_pixels() {
        let snap = Snap { s: 1.25 };
        let (first, _) = span(snap, 27.2, 1116., 0, 53, 4.);
        let (_, last) = span(snap, 27.2, 1116., 52, 53, 4.);
        // The row starts and ends at the box's edges (less the gap at the far end).
        assert!((first - snap.edge(27.2)).abs() < 1e-4);
        assert!((last - (snap.edge(27.2 + 1116.) - 4. / 1.25)).abs() < 1e-4);
        for i in 0..53 {
            let (a, b) = span(snap, 27.2, 1116., i, 53, 4.);
            assert!(((a * 1.25) - (a * 1.25).round()).abs() < 1e-3);
            assert!(((b * 1.25) - (b * 1.25).round()).abs() < 1e-3);
            assert!(b > a);
        }
    }

    #[test]
    fn run_corners_round_only_at_the_track_ends() {
        assert_eq!(ends(true, false, 3.), [3., 0., 0., 3.]);
        assert_eq!(ends(false, true, 3.), [0., 3., 3., 0.]);
        assert_eq!(ends(false, false, 3.), [0.; 4]);
    }
}
