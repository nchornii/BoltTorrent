//! The queue of downloads moved by hand in the list: a row that has a place in it is dragged
//! between the others of its group, a line shows where it lands. Alt+↑ and Alt+↓ do the same by one
//! place. In any other order than the queue's the list says so instead of taking the row nowhere.
//! Tablo's rows and table and Classic's table are one [`QueueList`] here; the arithmetic is
//! `queue.rs`.

use std::{collections::{HashMap, HashSet}, rc::Rc, time::Duration};

use gpui_kit::{
    App, AsyncApp, Context, Div, Entity, Hsla, InteractiveElement as _, ParentElement as _, Pixels, Point,
    ScrollHandle, SharedString, Stateful, StatefulInteractiveElement as _, Styled as _, Task,
    WeakEntity, Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{StateName, Torrent},
    i18n::{L, Lf},
    model::{AppModel, SortKey, ToastAction, ToastTone},
    theme::{self, Palette},
    views::{classic::groups::Line, drag},
};

use super::{ListView, actions, queue, ui::tip, viewport::Steps};

/// A row of the queue dragged: its hash.
#[derive(Clone)]
pub(super) struct QueueMove(pub String);

/// What a list knows of the button held over its rows.
#[derive(Default)]
pub(crate) struct Held {
    /// Where the button last went down.
    pub pressed_at: Option<Point<Pixels>>,
    dragged: Option<Dragged>,
    /// The scrolling a drag started, while it lasts.
    scrolling: Option<Task<()>>,
}

/// What the list knows of a drag while it lasts.
struct Dragged {
    hash: String,
    /// Where it began and where the pointer is.
    from: Point<Pixels>,
    at: Point<Pixels>,
    /// The pointer is over the list: let go anywhere else, nothing of the queue moves.
    over: bool,
    /// The rows that go: the dragged one, or all of the picked if it is one of them; none when it
    /// has no place in the queue (Classic's rows are dragged to a category too).
    taken: Vec<String>,
    /// Where they land, none where nothing would change.
    land: Option<Land>,
}

struct Land {
    /// The line's place in the list, from its top.
    top: f32,
    /// The engine's calls that bring them there.
    calls: Vec<(String, u32)>,
}

impl Held {
    /// The row is on its way elsewhere.
    pub fn has(&self, hash: &str) -> bool {
        self.dragged.as_ref().is_some_and(|d| d.taken.iter().any(|h| h == hash))
    }

    /// Esc: the drag is over and nothing moves. False when there was none.
    pub fn let_go(&mut self) -> bool {
        self.dragged.take().is_some()
    }
}

/// A list as it was drawn last: its scroll area, where the lines stand in it, the rows, and the
/// lines (none while a row's place is its line).
pub(crate) struct Laid<'a> {
    pub scroll: &'a ScrollHandle,
    pub steps: &'a Steps,
    pub rows: &'a [String],
    pub lines: &'a [Line],
}

/// How near an edge of the list the pointer makes it scroll, and by how much a tick at the most.
const EDGE: f32 = 44.;
const FASTEST: f32 = 14.;
const TICK: Duration = Duration::from_millis(16);
/// A press that slipped less than this is a click.
const SLIP: f32 = 6.;

/// It can be moved: it has a place in the queue, and the list shows it there. What is in error
/// stands at the head of the list, out of its place.
pub(crate) fn movable(t: &Torrent) -> bool {
    queue::in_line(t) && t.state != StateName::Error
}

/// The rows `hash` can stand among, each with its line: those that can be moved, under its own
/// heading. Between them, and only there, a drop is seen where the line was. Where what runs and
/// what waits stand under headings of their own (`by_state`) the two are one queue still: a waiting
/// one let go among the running ones begins, and stands there.
fn lane<'a>(rows: &[&'a Torrent], lines: &[Line], hash: &str, by_state: bool) -> Vec<(usize, &'a Torrent)> {
    let turns = |t: &Torrent| matches!(t.state, StateName::Downloading | StateName::Queued);
    let (mut head, mut own) = (0, None);
    let mut all = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        match line {
            Line::Head(_) => head += 1,
            Line::Row(r) if movable(rows[*r]) => {
                if rows[*r].info_hash == hash {
                    own = Some((head, by_state && turns(rows[*r])));
                }
                all.push((head, i, rows[*r]));
            }
            Line::Row(_) => {}
        }
    }
    let Some((own, joined)) = own else {
        return Vec::new();
    };
    all.into_iter().filter(|x| x.0 == own || joined && turns(x.2)).map(|x| (x.1, x.2)).collect()
}

/// Which row of the lane is nearest to `y`, and whether the drop is under it.
fn nearest(lane: &[(usize, &Torrent)], steps: &Steps, y: f32) -> Option<(usize, bool)> {
    let last = lane.len().checked_sub(1)?;
    let line = steps.at(y.max(0.));
    let k = lane.partition_point(|x| x.0 < line);
    Some(match lane.get(k) {
        None => (last, true),
        Some(x) if x.0 == line => (k, y > (steps.top(line) + steps.top(line + 1)) / 2.),
        Some(_) => (k, false),
    })
}

/// How far the list goes in a tick with the pointer at `y` of its `h`: up before nought.
fn pull(y: f32, h: f32) -> f32 {
    let edge = EDGE.min(h / 3.);
    let near = |d: f32| (1. - d / edge).clamp(0., 1.) * FASTEST;
    if y < edge {
        -near(y)
    } else {
        near(h - y)
    }
}

/// A list whose downloads are moved in the queue by hand.
pub(crate) trait QueueList: Sized + 'static {
    fn queue_model(&self) -> &Entity<AppModel>;
    fn held(&self) -> &Held;
    fn held_mut(&mut self) -> &mut Held;
    fn laid(&self) -> Laid<'_>;
    /// The list stands in the order of the queue, turned round or not; none: in another.
    fn by_queue(&self, cx: &App) -> Option<bool>;
    /// Its headings tell what runs from what waits.
    fn by_state(&self, _: &App) -> bool {
        false
    }
    /// Brings the list into the order of the queue.
    fn show_queue(m: &mut AppModel, cx: &mut Context<AppModel>);

    /// The grip in the left margin of a row under the pointer: this one can be dragged.
    fn grip_of(&self, t: &Torrent, left: f32, p: &Palette, cx: &App) -> Option<Stateful<Div>> {
        let shown = self.held().dragged.is_none() && movable(t) && self.by_queue(cx).is_some();
        let h = &t.info_hash;
        shown.then(|| {
            div()
                .id(SharedString::from(format!("grip-{h}")))
                .debug_selector(|| format!("grip-{h}"))
                .absolute()
                .left(px(left))
                .top_0()
                .bottom_0()
                .w(px(12.))
                .flex()
                .items_center()
                .cursor_grab()
                .child(theme::svg_icon("grip-vertical", 12., p.text_3))
                .tooltip(tip(L(
                    "Drag to change the queue (Alt+↑, Alt+↓)",
                    "Перетащите, чтобы изменить очередь (Alt+↑, Alt+↓)",
                )))
        })
    }

    /// The row `hash` is dragged to `at`; `over`: the pointer is over the list.
    fn drag_moves(&mut self, hash: &str, at: Point<Pixels>, over: bool, cx: &mut Context<Self>) {
        match &mut self.held_mut().dragged {
            Some(d) if d.hash == hash => (d.at, d.over) = (at, over),
            _ => {
                let taken = taken(self.queue_model().read(cx), hash);
                let held = self.held_mut();
                held.dragged = Some(Dragged {
                    hash: hash.to_owned(),
                    // Where the button went down: a quick drag has no move to tell of near it.
                    from: held.pressed_at.unwrap_or(at),
                    at,
                    over,
                    taken,
                    land: None,
                });
            }
        }
        self.scroll_by_drag(cx);
        cx.notify();
    }

    /// Works out where the dragged rows land, from what this frame shows.
    fn aim(&mut self, rows: &[&Torrent], lines: &[Line], all: &[&Torrent], cx: &App) {
        let Some(mut d) = self.held_mut().dragged.take() else { return };
        if !cx.has_active_drag() {
            // Let go outside the list: nothing moves.
            return;
        }
        d.land = land(self, &mut d, rows, lines, all, cx);
        self.held_mut().dragged = Some(d);
    }

    /// The line where they land, over the list's rows.
    fn landing(&self, color: Hsla) -> Option<Div> {
        let land = self.held().dragged.as_ref()?.land.as_ref()?;
        let scroll = self.laid().scroll;
        let y = land.top + scroll.offset().y.as_f32();
        let h = scroll.bounds().size.height.as_f32();
        (y > -2. && y < h + 2.).then(|| {
            drag::marker(false, color)
                .debug_selector(|| "queue-landing".into())
                .top(px((y - 1.).clamp(0., (h - 2.).max(0.))))
        })
    }

    /// The row `hash` was let go over the list.
    fn drag_ends(&mut self, hash: &str, window: &Window, cx: &mut Context<Self>) {
        let Some(d) = self.held_mut().dragged.take() else { return };
        cx.notify();
        let model = self.queue_model().clone();
        if (d.at - d.from).magnitude() as f32 <= SLIP {
            // A press that slipped was a click, with its Ctrl or Shift.
            let (mods, rows) = (window.modifiers(), self.laid().rows);
            model.update(cx, |m, cx| m.pick_row(rows, hash, mods.secondary(cx), mods.shift, cx));
            return;
        }
        if d.taken.is_empty() {
            return;
        }
        if self.by_queue(cx).is_none() {
            self.say_other_order(cx);
            return;
        }
        // What was dragged is what one looks at now.
        model.update(cx, |m, cx| {
            if !m.picked.iter().any(|h| h == hash) {
                m.select(Some(hash.to_owned()), cx);
            }
        });
        if let Some(land) = d.land {
            actions::move_in_line(&model, land.calls, cx);
        }
    }

    /// «Очереди здесь не видно»: with the button that brings its order.
    fn say_other_order(&self, cx: &mut Context<Self>) {
        self.queue_model().clone().update(cx, |m, cx| {
            let show = ToastAction {
                label: L("Show the queue", "Показать очередь").to_owned(),
                run: Rc::new(Self::show_queue),
            };
            m.toast(
                L(
                    "The list is not in the order of the queue",
                    "Список стоит не по очереди",
                ),
                ToastTone::Info,
                Some(8),
                Some(show),
                cx,
            );
        });
    }

    /// Near the top or the bottom of the list the drag scrolls it, for as long as it stays there.
    fn scroll_by_drag(&mut self, cx: &mut Context<Self>) {
        if self.held().scrolling.is_some() || self.drag_pull() == 0. {
            return;
        }
        let task = cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                cx.background_executor().timer(TICK).await;
                let goes = this.update(cx, |this, cx| {
                    let by = if cx.has_active_drag() { this.drag_pull() } else { 0. };
                    if by == 0. {
                        this.held_mut().scrolling = None;
                        return false;
                    }
                    let Laid { scroll, steps, .. } = this.laid();
                    let mut to = scroll.offset();
                    let h = scroll.bounds().size.height.as_f32();
                    let end = (steps.height() - h).max(0.);
                    to.y = px((to.y.as_f32() - by).clamp(-end, 0.));
                    scroll.set_offset(to);
                    cx.notify();
                    true
                });
                if !matches!(goes, Ok(true)) {
                    break;
                }
            }
        });
        self.held_mut().scrolling = Some(task);
    }

    fn drag_pull(&self) -> f32 {
        let Some(d) = self.held().dragged.as_ref().filter(|d| !d.taken.is_empty()) else {
            return 0.;
        };
        let b = self.laid().scroll.bounds();
        // Beside the list, or far over it, it is on its way elsewhere.
        let over = d.at.x >= b.left() && d.at.x <= b.right();
        let y = (d.at.y - b.top()).as_f32();
        let h = b.size.height.as_f32();
        if over && y > -EDGE && y < h + EDGE { pull(y, h) } else { 0. }
    }

    /// The engine's calls of Alt+↑/↓: the picked downloads, or the one the keys are on, go one
    /// place up or down among the rows of their group. None: the keys are on none that can go.
    fn step_in_queue(&self, up: bool, cx: &App) -> Option<Vec<(String, u32)>> {
        let m = self.queue_model().read(cx);
        let Laid { rows: names, lines, .. } = self.laid();
        let hash = m.selected.get(m.mode).as_ref().filter(|h| names.contains(h))?;
        if !m.torrent(hash).is_some_and(movable) {
            return None;
        }
        let all = m.list_torrents();
        let line: Vec<String> = queue::line(&all).iter().map(|t| t.info_hash.clone()).collect();
        let mut taken = taken(m, hash);
        let goal = if let Some(turned) = self.by_queue(cx) {
            let by: HashMap<&str, &Torrent> = all.iter().map(|t| (t.info_hash.as_str(), *t)).collect();
            let rows: Vec<&Torrent> =
                names.iter().filter_map(|h| by.get(h.as_str()).copied()).collect();
            let plain: Vec<Line>;
            let lines = if lines.is_empty() {
                plain = (0..rows.len()).map(Line::Row).collect();
                &plain
            } else {
                lines
            };
            let mut shown: Vec<String> = lane(&rows, lines, hash, self.by_state(cx))
                .iter()
                .map(|x| x.1.info_hash.clone())
                .collect();
            if turned {
                shown.reverse();
            }
            taken.retain(|h| shown.contains(h));
            queue::through(&line, &shown, &queue::stepped(&shown, &taken, up != turned), &taken)
        } else {
            queue::stepped(&line, &taken, up)
        };
        Some(queue::steps(&line, &taken, &goal))
    }
}

impl QueueList for ListView {
    fn queue_model(&self) -> &Entity<AppModel> {
        &self.model
    }

    fn held(&self) -> &Held {
        &self.held
    }

    fn held_mut(&mut self) -> &mut Held {
        &mut self.held
    }

    fn laid(&self) -> Laid<'_> {
        Laid {
            scroll: &self.scroll,
            steps: &self.steps,
            rows: &self.rows,
            lines: &self.lines,
        }
    }

    fn by_queue(&self, cx: &App) -> Option<bool> {
        let order = self.queue_model().read(cx).cur_order();
        (order.by == SortKey::State).then_some(order.turned)
    }

    fn show_queue(m: &mut AppModel, cx: &mut Context<AppModel>) {
        if m.cur_order().by != SortKey::State {
            m.set_sort(SortKey::State, cx);
        }
    }
}

impl ListView {
    /// Makes a row of the queue one that can be dragged; the others stay as they are.
    pub(super) fn queue_row(&self, el: Stateful<Div>, t: &Torrent, cx: &App) -> Stateful<Div> {
        if !movable(t) {
            return el;
        }
        let model = self.model.clone();
        let name = t.name.clone();
        let by_queue = self.by_queue(cx).is_some();
        el.when(self.held.has(&t.info_hash), |d| d.opacity(0.4))
            .on_drag(QueueMove(t.info_hash.clone()), move |v, at, _, cx| {
                let n = taken(model.read(cx), &v.0).len();
                let mut label = match n > 1 {
                    true => Lf!("{n} downloads", "Загрузок: {n}"),
                    _ if name.chars().count() > 40 => name.chars().take(39).chain(['…']).collect(),
                    _ => name.clone(),
                };
                if !by_queue {
                    label = Lf!("{label} · the list is in another order", "{label} · список стоит не по очереди");
                }
                drag::Ghost::new(label, Some("list-ordered"), at, cx)
            })
    }

    pub(super) fn grip(&self, t: &Torrent, left: f32, p: &Palette, cx: &App) -> Option<Stateful<Div>> {
        let under = self.hovered.as_ref() == Some(&t.info_hash) && self.popup.is_none();
        under.then(|| self.grip_of(t, left, p, cx))?
    }

    /// Alt+↑/↓; on a row that has no place in the queue the keys just move the selection.
    pub(crate) fn queue_step(&mut self, up: bool, cx: &mut Context<Self>) {
        let Some(calls) = self.step_in_queue(up, cx) else {
            return self.step(!up, false, cx);
        };
        self.kbd = true;
        actions::move_in_line(&self.model, calls, cx);
    }
}

/// Where the dragged rows land among what this frame shows.
fn land(
    list: &impl QueueList,
    d: &mut Dragged,
    rows: &[&Torrent],
    lines: &[Line],
    all: &[&Torrent],
    cx: &App,
) -> Option<Land> {
    let turned = list.by_queue(cx).filter(|_| d.over && !d.taken.is_empty())?;
    let Laid { scroll, steps, .. } = list.laid();
    let lane = lane(rows, lines, &d.hash, list.by_state(cx));
    let y = (d.at.y - scroll.bounds().top() - scroll.offset().y).as_f32();
    let (k, under) = nearest(&lane, steps, y)?;
    let (line, by) = (lane[k].0, lane[k].1.info_hash.as_str());
    // Turned round, the list has the first of the queue at the bottom.
    let to = if under != turned { queue::Place::After(by) } else { queue::Place::Before(by) };
    let queue: Vec<String> = queue::line(all).iter().map(|t| t.info_hash.clone()).collect();
    // Only rows of the lane go: those under another heading would not be seen at the line.
    d.taken.retain(|h| lane.iter().any(|x| x.1.info_hash == *h));
    let calls = queue::steps(&queue, &d.taken, &queue::moved(&queue, &d.taken, to));
    (!calls.is_empty()).then(|| Land {
        top: steps.top(line + usize::from(under)),
        calls,
    })
}

/// What goes when `hash` is dragged: all of the picked that can be moved, if it is one of them;
/// nothing when it cannot go itself.
fn taken(m: &AppModel, hash: &str) -> Vec<String> {
    if !m.torrent(hash).is_some_and(movable) {
        return Vec::new();
    }
    if !m.picked.iter().any(|h| h == hash) {
        return vec![hash.to_owned()];
    }
    let picked: HashSet<&str> = m.picked.iter().map(String::as_str).collect();
    let can = m.list_torrents();
    can.into_iter()
        .filter(|t| movable(t) && picked.contains(t.info_hash.as_str()))
        .map(|t| t.info_hash.clone())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{api::Kind, views::list::sort::tests::torrent};

    fn download(name: &str, state: StateName, place: u32) -> Torrent {
        let mut t = torrent(name, Kind::Intake, state);
        t.queue_pos = Some(place);
        t
    }

    #[test]
    fn a_row_lands_among_those_of_its_own_heading() {
        let e = download("e", StateName::Error, 0);
        let a = download("a", StateName::Downloading, 1);
        let b = download("b", StateName::Queued, 3);
        let p = download("p", StateName::Paused, 2);
        let s = torrent("s", Kind::Air, StateName::Seeding);
        let rows = [&e, &a, &b, &s, &p];
        let lines = [
            Line::Head(0), Line::Row(0), Line::Head(1), Line::Row(1), Line::Row(2),
            Line::Head(2), Line::Row(3), Line::Head(3), Line::Row(4),
        ];
        let own = lane(&rows, &lines, "b", false);
        assert_eq!(own.iter().map(|x| x.0).collect::<Vec<_>>(), [3, 4]);
        assert_eq!(lane(&rows, &lines, "p", false).len(), 1);
        assert!(lane(&rows, &lines, "e", false).is_empty(), "it stands out of its place");

        let steps = Steps::new(9, 30., 20., vec![0, 2, 5, 7]);
        let at = |y| nearest(&own, &steps, y).unwrap();
        // Over everything, over the lane's first row, in its halves, under the last, under all.
        assert_eq!((at(-50.), at(5.)), ((0, false), (0, false)));
        let top = steps.top(3);
        assert_eq!((at(top + 5.), at(top + 25.)), ((0, false), (0, true)));
        assert_eq!((at(top + 35.), at(top + 55.)), ((1, false), (1, true)));
        assert_eq!((at(top + 65.), at(5000.)), ((1, true), (1, true)));
        assert_eq!(nearest(&[], &steps, 10.), None);
    }

    /// Classic's headings by status: «Качаются», the seeds, «В очереди», «На паузе».
    #[test]
    fn what_runs_and_what_waits_are_one_queue_under_two_headings() {
        let a = download("a", StateName::Downloading, 0);
        let s = torrent("s", Kind::Air, StateName::Seeding);
        let b = download("b", StateName::Queued, 1);
        let p = download("p", StateName::Paused, 2);
        let rows = [&a, &s, &b, &p];
        let lines = [
            Line::Head(0), Line::Row(0), Line::Head(1), Line::Row(1), Line::Head(2), Line::Row(2),
            Line::Head(3), Line::Row(3),
        ];
        let of = |hash: &str, by_state| {
            lane(&rows, &lines, hash, by_state).iter().map(|x| x.0).collect::<Vec<_>>()
        };
        assert_eq!((of("b", true), of("a", true)), (vec![1, 5], vec![1, 5]));
        assert_eq!((of("b", false), of("p", true)), (vec![5], vec![7]));
    }

    #[test]
    fn the_list_scrolls_near_its_edges_and_faster_at_them() {
        assert_eq!(pull(200., 400.), 0.);
        assert!(pull(30., 400.) < 0. && pull(10., 400.) < pull(30., 400.));
        assert_eq!(pull(0., 400.), -FASTEST);
        assert!(pull(390., 400.) > 0.);
        // A list of two rows still has a middle that stands.
        assert_eq!(pull(40., 80.), 0.);
    }
}
