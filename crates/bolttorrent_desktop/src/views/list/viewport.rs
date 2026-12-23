//! Fixed-height torrent rows. Spacers keep the full extent for the existing scrollbar.
//! Rows of their own heights, in a list somewhere inside a scroll area: `Lines`.
use gpui_kit::{
    AnyElement, Div, EntityId, ParentElement as _, Pixels, Point, ScrollHandle, Styled, Window,
    div, point, px,
};
use std::{cell::RefCell, collections::HashMap, hash::Hash, ops::Range, rc::Rc};

const OVERSCAN: usize = 6;

pub(crate) struct Rows {
    pub range: Range<usize>,
    n: usize,
    height: f32,
}

impl Rows {
    fn layout(n: usize, height: f32, top: f32, viewport: f32) -> Self {
        let top = top.clamp(0., (n as f32 * height - viewport).max(0.));
        let start = ((top / height).floor() as usize).saturating_sub(OVERSCAN);
        let end = (((top + viewport) / height).ceil() as usize + OVERSCAN).min(n);
        Self {
            range: start..end,
            n,
            height,
        }
    }

    pub fn new(scroll: &ScrollHandle, n: usize, height: f32, window: &Window) -> Self {
        let viewport = scroll.bounds().size.height.as_f32();
        let viewport = if viewport > 0. {
            viewport
        } else {
            crate::chrome::room(window).height.as_f32()
        };
        Self::layout(n, height, -scroll.offset().y.as_f32(), viewport)
    }

    pub fn reveal(scroll: &ScrollHandle, i: usize, height: f32) {
        let mut offset = scroll.offset();
        let viewport = scroll.bounds().size.height.as_f32().max(height);
        let top = i as f32 * height;
        let y = (-offset.y.as_f32()).clamp((top + height - viewport).max(0.), top);
        offset.y = px(-y);
        scroll.set_offset(offset);
    }

    /// Under the start of row `i`, in the window: where its menu opens from the keyboard. The
    /// list's own edge for a row scrolled out of sight.
    pub fn under(scroll: &ScrollHandle, i: usize, height: f32) -> Point<Pixels> {
        let b = scroll.bounds();
        let y = b.top() + scroll.offset().y + px((i + 1) as f32 * height);
        point(b.left() + px(40.), y.max(b.top()).min(b.bottom()))
    }

    fn spacer(&self, n: usize) -> Option<Div> {
        (n > 0).then(|| div().flex_shrink_0().h(px(n as f32 * self.height)))
    }
    pub fn before(&self) -> Option<Div> {
        self.spacer(self.range.start)
    }
    pub fn after(&self) -> Option<Div> {
        self.spacer(self.n - self.range.end)
    }
}

/// A list of rows of one height with lower lines among them, whose places are known: the headings
/// of the table's groups. What to draw, and where a line is, costs the same for any length.
#[derive(Clone, Default, Debug)]
pub(crate) struct Steps {
    n: usize,
    /// The height of a row, of a heading.
    pub row: f32,
    pub low: f32,
    /// The places of the headings, in order.
    heads: Vec<usize>,
}

impl Steps {
    pub fn new(n: usize, row: f32, low: f32, heads: Vec<usize>) -> Self {
        Self { n, row, low, heads }
    }

    /// Where line `i` begins; for `n`, where the last one ends.
    pub fn top(&self, i: usize) -> f32 {
        let heads = self.heads.partition_point(|h| *h < i);
        i as f32 * self.row - heads as f32 * (self.row - self.low)
    }

    pub fn height(&self) -> f32 {
        self.top(self.n)
    }

    /// The line at `y`.
    pub fn at(&self, y: f32) -> usize {
        // Between the answers for rows alone and for headings alone.
        let (mut low, mut high) = (0, self.n);
        while low < high {
            let mid = (low + high) / 2;
            if self.top(mid + 1) <= y { low = mid + 1 } else { high = mid }
        }
        low
    }

    /// The lines in sight (and a few beyond), with the room of those above and below them.
    pub fn part(&self, scroll: &ScrollHandle, window: &Window) -> (Range<usize>, f32, f32) {
        let viewport = scroll.bounds().size.height.as_f32();
        let viewport = if viewport > 0. {
            viewport
        } else {
            crate::chrome::room(window).height.as_f32()
        };
        self.layout(-scroll.offset().y.as_f32(), viewport)
    }

    fn layout(&self, y: f32, viewport: f32) -> (Range<usize>, f32, f32) {
        let y = y.clamp(0., (self.height() - viewport).max(0.));
        let start = self.at(y).saturating_sub(OVERSCAN);
        let end = (self.at(y + viewport) + 1 + OVERSCAN).min(self.n);
        (start..end, self.top(start), self.height() - self.top(end))
    }

    /// Whether line `i` is in sight, all of it.
    pub fn seen(&self, scroll: &ScrollHandle, i: usize) -> bool {
        let y = -scroll.offset().y.as_f32();
        self.top(i) >= y - 0.5 && self.top(i + 1) <= y + scroll.bounds().size.height.as_f32() + 0.5
    }

    /// Scrolls the least that brings line `i` in sight.
    pub fn reveal(&self, scroll: &ScrollHandle, i: usize) {
        let (top, bottom) = (self.top(i), self.top(i + 1));
        let viewport = scroll.bounds().size.height.as_f32().max(bottom - top);
        let mut offset = scroll.offset();
        offset.y = px(-(-offset.y.as_f32()).clamp((bottom - viewport).max(0.), top));
        scroll.set_offset(offset);
    }

    /// Under the start of line `i`, in the window (`Rows::under`).
    pub fn under(&self, scroll: &ScrollHandle, i: usize) -> Point<Pixels> {
        let b = scroll.bounds();
        let y = b.top() + scroll.offset().y + px(self.top(i + 1));
        point(b.left() + px(40.), y.max(b.top()).min(b.bottom()))
    }
}

/// What a row is known by in `Lines`: its own identity, not its place, so a new order keeps the
/// heights.
pub(crate) fn line_key(of: impl Hash) -> u64 {
    use std::hash::{BuildHasher as _, BuildHasherDefault, DefaultHasher};
    BuildHasherDefault::<DefaultHasher>::default().hash_one(of)
}

/// A list that stands somewhere inside a scroll area, under a heading or other rows, and whose
/// rows may differ in height (a title on two lines, a name being edited). Only the rows in
/// sight are drawn; the place of the others is kept by their height when they were last drawn,
/// or by the usual one.
#[derive(Clone, Default)]
pub(crate) struct Lines(Rc<RefCell<Measured>>);

#[derive(Default)]
struct Measured {
    /// Where the list begins in the scroll area's content.
    top: f32,
    /// The list's width and the text size the heights are for.
    setup: (f32, f32),
    /// The height most rows have; None before any was drawn.
    usual: Option<f32>,
    /// The rows of another height.
    odd: HashMap<u64, f32>,
    /// The part and the offset a correction was last drawn for: it is asked for once.
    corrected: Option<(usize, usize, u32, u32)>,
}

impl Measured {
    fn note(&mut self, rows: &[(u64, f32)]) {
        if self.usual.is_none() && !rows.is_empty() {
            let mut all: Vec<f32> = rows.iter().map(|r| r.1).collect();
            all.sort_by(f32::total_cmp);
            self.usual = Some(all[all.len() / 2].max(1.));
        }
        let Some(usual) = self.usual else { return };
        for (key, h) in rows {
            if (h - usual).abs() < 0.5 {
                self.odd.remove(key);
            } else {
                self.odd.insert(*key, *h);
            }
        }
    }
}

/// The rows to draw now and the room of the ones before and after them.
pub(crate) struct Part {
    pub range: Range<usize>,
    n: usize,
    before: f32,
    after: f32,
    usual: f32,
}

impl Part {
    /// `y`: how far into the list the view begins; `odd`: a row's height if it is not `usual`.
    fn layout(
        n: usize,
        usual: f32,
        y: f32,
        viewport: f32,
        odd: Option<&dyn Fn(usize) -> Option<f32>>,
    ) -> Self {
        // The rows' upper edges, the last one's lower edge at the end. Not needed while all
        // rows are alike.
        let edges: Option<Vec<f32>> = odd.map(|odd| {
            let mut at = 0.;
            let mut v = Vec::with_capacity(n + 1);
            for i in 0..n {
                v.push(at);
                at += odd(i).unwrap_or(usual);
            }
            v.push(at);
            v
        });
        let edge = |i: usize| edges.as_ref().map_or(i as f32 * usual, |e| e[i]);
        let row_at = |y: f32| match &edges {
            None => (y / usual).floor() as usize,
            Some(e) => e.partition_point(|x| *x <= y).saturating_sub(1),
        };
        let all = edge(n);
        let y = y.clamp(0., (all - viewport).max(0.));
        let start = row_at(y).min(n).saturating_sub(OVERSCAN);
        let end = (row_at(y + viewport) + 1 + OVERSCAN).min(n);
        Self {
            range: start..end,
            n,
            before: edge(start),
            after: all - edge(end),
            usual,
        }
    }
}

impl Lines {
    /// Where the list began in the scroll area's content when it was last drawn (0 before).
    pub fn top(&self) -> f32 {
        self.0.borrow().top
    }

    /// Which of the `n` rows to draw at the scroll area's offset. `guess` is their height until
    /// one was drawn, `key` the row's `line_key`, `keep` a row that is drawn wherever it is (a
    /// box with the keyboard's focus).
    pub fn part(
        &self,
        scroll: &ScrollHandle,
        n: usize,
        guess: f32,
        key: impl Fn(usize) -> u64,
        keep: Option<usize>,
        window: &Window,
    ) -> Part {
        let m = self.0.borrow();
        let viewport = scroll.bounds().size.height.as_f32();
        let viewport = if viewport > 0. {
            viewport
        } else {
            crate::chrome::room(window).height.as_f32()
        };
        let odd = |i: usize| m.odd.get(&key(i)).copied();
        let mut part = Part::layout(
            n,
            m.usual.unwrap_or(guess),
            -scroll.offset().y.as_f32() - m.top,
            viewport,
            (!m.odd.is_empty()).then_some(&odd),
        );
        if let Some(k) = keep.filter(|k| *k < n && !part.range.contains(k)) {
            // Rarely, so the rows between are simply drawn too.
            let (start, end) = (part.range.start.min(k), part.range.end.max(k + 1));
            let room = |r: Range<usize>| r.map(|i| odd(i).unwrap_or(part.usual)).sum::<f32>();
            part.before -= room(start..part.range.start);
            part.after -= room(part.range.end..end);
            part.range = start..end;
        }
        part
    }

    /// The list with the rows of `part`, each with its key. It measures them as they are drawn;
    /// when they turn out not to fill the view (the first time, after a resize), `view` is
    /// drawn once more.
    pub fn list(
        &self,
        part: Part,
        rows: Vec<(u64, AnyElement)>,
        scroll: &ScrollHandle,
        view: EntityId,
    ) -> Div {
        let (keys, rows): (Vec<u64>, Vec<AnyElement>) = rows.into_iter().unzip();
        let (m, scroll) = (self.0.clone(), scroll.clone());
        let room = |h: f32| div().flex_shrink_0().h(px(h.max(0.)));
        div()
            .flex_shrink_0()
            .flex()
            .flex_col()
            .child(room(part.before))
            .children(rows)
            .child(room(part.after))
            .on_children_prepainted(move |b, window, _| {
                let [first, drawn @ .., last] = &b[..] else {
                    return;
                };
                let seen = scroll.bounds();
                let offset = scroll.offset().y.as_f32();
                let mut m = m.borrow_mut();
                let setup = (first.size.width.as_f32(), crate::theme::fs(1.).as_f32());
                if m.setup != setup {
                    *m = Measured {
                        setup,
                        ..Measured::default()
                    };
                }
                m.top = first.top().as_f32() - seen.top().as_f32() - offset;
                let heights: Vec<(u64, f32)> = keys
                    .iter()
                    .zip(drawn)
                    .map(|(k, b)| (*k, b.size.height.as_f32()))
                    .collect();
                m.note(&heights);
                let usual = m.usual.unwrap_or(part.usual);
                let gap = part.range.start > 0 && first.bottom() > seen.top()
                    || part.range.end < part.n && last.top() < seen.bottom();
                if gap || (usual - part.usual).abs() >= 0.5 {
                    let for_ = (
                        part.range.start,
                        part.range.end,
                        offset.to_bits(),
                        usual.to_bits(),
                    );
                    if m.corrected != Some(for_) {
                        m.corrected = Some(for_);
                        window.on_next_frame(move |_, cx| cx.notify(view));
                    }
                }
            })
    }

    /// Scrolls the least that brings row `i` in sight (`key`, `guess`: as for `part`).
    pub fn reveal(&self, scroll: &ScrollHandle, i: usize, guess: f32, key: impl Fn(usize) -> u64) {
        let m = self.0.borrow();
        let usual = m.usual.unwrap_or(guess);
        let high = |i: usize| m.odd.get(&key(i)).copied().unwrap_or(usual);
        // Every row above is as high as most, but for the few that were seen to differ.
        let top = m.top + if m.odd.is_empty() { i as f32 * usual } else { (0..i).map(high).sum() };
        let bottom = top + high(i);
        let viewport = scroll.bounds().size.height.as_f32().max(high(i));
        let mut offset = scroll.offset();
        offset.y = px(-(-offset.y.as_f32()).clamp((bottom - viewport).max(0.), top));
        scroll.set_offset(offset);
    }

    /// Under the start of row `i` as it is drawn now: where its menu opens from the keyboard.
    pub fn under(&self, scroll: &ScrollHandle, i: usize, guess: f32, key: impl Fn(usize) -> u64) -> Point<Pixels> {
        let m = self.0.borrow();
        let usual = m.usual.unwrap_or(guess);
        let high = |i: usize| m.odd.get(&key(i)).copied().unwrap_or(usual);
        let bottom: f32 = m.top + (0..=i).map(high).sum::<f32>();
        let b = scroll.bounds();
        let y = b.top() + scroll.offset().y + px(bottom);
        point(b.left() + px(40.), y.max(b.top()).min(b.bottom()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn low_lines_among_the_rows_are_counted() {
        let n = 20_003;
        let s = Steps::new(n, 34., 26., vec![0, 5, 12_000]);
        assert_eq!((s.top(0), s.top(1), s.top(5), s.top(6)), (0., 26., 162., 188.));
        assert_eq!(s.height(), n as f32 * 34. - 24.);
        assert_eq!((s.at(0.), s.at(25.9), s.at(26.), s.at(162.)), (0, 0, 1, 5));
        for y in [0., 40., 170., 400_000., 9_000_000.] {
            let (part, before, after) = s.layout(y, 780.);
            let y = y.min(s.height() - 780.);
            assert!(before <= y && s.top(part.end) >= y + 780., "{y} is covered");
            assert_eq!(after, s.height() - s.top(part.end));
            assert!(part.len() <= 780 / 34 + 3 + 2 * OVERSCAN);
        }
        // A list shorter than the view is drawn whole; an empty one is nothing.
        assert_eq!(Steps::new(3, 34., 26., vec![0]).layout(500., 780.), (0..3, 0., 0.));
        assert_eq!(Steps::new(0, 34., 26., vec![]).layout(0., 780.), (0..0, 0., 0.));
    }

    #[test]
    fn uneven_rows_are_found_by_their_heights() {
        // Every tenth row is three times as high.
        let odd = |i: usize| i.is_multiple_of(10).then_some(90.);
        let n = 20_000;
        let edge = |i: usize| i as f32 * 30. + (i.div_ceil(10)) as f32 * 60.;
        for y in [0., 40., 500., 20_130., 300_000., 5_000_000.] {
            let p = Part::layout(n, 30., y, 780., Some(&odd));
            assert_eq!(p.before, edge(p.range.start));
            assert_eq!(p.after, edge(n) - edge(p.range.end));
            let y = y.min(edge(n) - 780.);
            assert!(p.before <= y && edge(p.range.end) >= y + 780., "{y} is covered");
            assert!(p.range.len() <= 780 / 30 + 2 + 2 * OVERSCAN);
        }
        // Alike, they are found without a walk; a list shorter than the view is drawn whole.
        let p = Part::layout(n, 30., 3000., 780., None);
        assert_eq!((p.range.start, p.before), (100 - OVERSCAN, 2820.));
        assert_eq!(Part::layout(3, 30., -200., 780., None).range, 0..3);
        assert_eq!(Part::layout(0, 30., 50., 780., None).range, 0..0);
    }

    #[test]
    fn the_usual_height_is_what_most_rows_have() {
        let mut m = Measured::default();
        m.note(&[(1, 64.), (2, 32.), (3, 32.), (4, 32.2)]);
        assert_eq!(m.usual, Some(32.2));
        assert_eq!(m.odd.keys().copied().collect::<Vec<_>>(), [1]);
        m.note(&[(1, 32.)]);
        assert!(m.odd.is_empty());
    }

    #[test]
    fn scrolling_work_depends_on_screen_height_not_library_size() {
        for n in [0, 3, 5_000, 20_000] {
            for h in [27., 34., 52., 68.] {
                for y in [0., 500., 20130., 5_000_000.] {
                    let v = Rows::layout(n, h, y, 780.);
                    assert!(v.range.len() <= (780. / h).ceil() as usize + 1 + 2 * OVERSCAN);
                    assert!(v.range.end <= n);
                    if y > n as f32 * h {
                        assert_eq!(v.range.end, n);
                    }
                }
            }
        }
    }
}
