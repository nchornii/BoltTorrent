//! The hand over Classic's table, by the code of Tablo's list: the rows stand still while somebody
//! aims at one (`list::calm`), downloads are dragged to another place in the queue
//! (`list::queue_drag`), and Del goes on down the rows (`list::heir`). A row dragged to the
//! sidebar is filed there (`labels`), over the table it moves in the queue.

use std::time::Instant;

use gpui_kit::{App, Context, Div, Entity, Pixels, Point, Stateful};

use crate::{
    api::{Kind, Torrent},
    layout::GroupBy,
    model::AppModel,
    theme::Palette,
    views::list::{
        calm, heir,
        queue_drag::{Held, Laid, QueueList},
        viewport::Steps,
    },
};

use super::{ClassicView, Frame, Sort, filters::Part, groups, row_actions, size, table::Col};

/// What the hand does with the rows, and what waits until it is done.
#[derive(Default)]
pub(super) struct Hand {
    pub held: Held,
    aims: calm::Hand,
    /// The rows of the last frame were kept as they stood: they settle when the hand goes.
    late: bool,
    /// What the rows were filtered by.
    shown_for: Option<(Option<Kind>, Vec<Part>)>,
    /// The downloads in the order of the queue, as the rows have them.
    pub queue_was: Vec<String>,
    /// The torrent the last frame had selected.
    last: Option<String>,
    /// Where the lines of the table stand.
    pub steps: Steps,
}

impl Hand {
    pub fn press(&mut self, at: Point<Pixels>) {
        self.aims.press();
        self.held.pressed_at = Some(at);
    }

    /// The pointer moved over the table; `held`: with a button down.
    pub fn moves(&mut self, held: bool) {
        self.aims.moves(held, Instant::now());
    }
}

/// What the table was asked for: its network, the order, the headings, the language.
pub(super) type Asked = (Option<Kind>, Sort, GroupBy, crate::i18n::Lang);

impl ClassicView {
    /// Whether the rows keep their places now: a menu is open, something is dragged, the pointer
    /// aims at a row.
    pub(super) fn rows_held(&self, cx: &App) -> bool {
        self.row_menu.as_ref().is_some_and(|m| m.is_open())
            || cx.has_active_drag()
            || self.hand.aims.holds(self.hovered.is_some(), Instant::now())
    }

    /// Whether rows kept for a hand that has gone since are to settle.
    pub(super) fn settles(&mut self, held: bool) -> bool {
        !held && std::mem::take(&mut self.hand.late)
    }

    /// The rows are being worked out for `parts` of the filters: those of the last frame that stay
    /// though the filter lets them go (paused under «Качаются»), for the next one would slide
    /// under the hand.
    pub(super) fn staying(&mut self, held: bool, scope: Option<Kind>, parts: &[Part]) -> Vec<String> {
        self.hand.late = held;
        let now = Some((scope, parts.to_vec()));
        let same = self.hand.shown_for == now;
        self.hand.shown_for = now;
        if held && same && !parts.is_empty() { self.rows.clone() } else { Vec::new() }
    }

    /// The button went up.
    pub(super) fn hand_off(&mut self, cx: &mut Context<Self>) {
        self.hand.aims.let_go();
        cx.notify();
    }

    /// Whether the row of `hash` was in sight in the last frame, all of it.
    pub(super) fn in_sight(&self, hash: &str) -> bool {
        let row = self.rows.iter().position(|h| h == hash);
        let line = row.and_then(|i| if self.lines.is_empty() { Some(i) } else { groups::line_of(&self.lines, i) });
        line.is_some_and(|i| self.hand.steps.seen(&self.scroll, i))
    }

    /// The selected torrent was removed: the row that took its place among `now` is selected, so
    /// that Del goes on down the table. `self.rows` are still those of the last frame.
    pub(super) fn pass_on(&mut self, f: &mut Frame, now: &[&Torrent], cx: &mut Context<Self>) {
        if f.selected.is_none()
            && let Some(was) = &self.hand.last
            && self.model.read(cx).torrent(was).is_none()
            && let Some(next) = heir(&self.rows, was, now)
        {
            self.model.update(cx, |m, cx| m.select(Some(next.clone()), cx));
            f.selected = Some(next);
        }
    }

    /// The frame is worked out: what the next one compares with.
    pub(super) fn note_frame(&mut self, f: &Frame) {
        self.hand.last.clone_from(&f.selected);
        // A heading is as high as a row.
        self.hand.steps = Steps::new(f.lines.len(), size::row(), size::row(), Vec::new());
    }

    pub(super) fn grip(&self, t: &Torrent, p: &Palette, cx: &App) -> Option<Stateful<Div>> {
        let under = self.hovered.as_ref() == Some(&t.info_hash) && self.row_menu.is_none();
        under.then(|| self.grip_of(t, 0., p, cx))?
    }

    /// Alt+↑, Alt+↓ and the arrows of the toolbar: the picked downloads, or the selected one, by
    /// one place among the rows one sees.
    pub(super) fn queue_selected(&mut self, up: bool, cx: &mut Context<Self>) {
        if self.model.read(cx).stats_open {
            return;
        }
        if let Some(calls) = self.step_in_queue(up, cx) {
            self.kbd = true;
            row_actions::move_in_line(&self.model, calls, cx);
        }
    }
}

impl QueueList for ClassicView {
    fn queue_model(&self) -> &Entity<AppModel> {
        &self.model
    }

    fn held(&self) -> &Held {
        &self.hand.held
    }

    fn held_mut(&mut self) -> &mut Held {
        &mut self.hand.held
    }

    fn laid(&self) -> Laid<'_> {
        Laid {
            scroll: &self.scroll,
            steps: &self.hand.steps,
            rows: &self.rows,
            lines: &self.lines,
        }
    }

    /// «№» counts the downloads in the order of the queue.
    fn by_queue(&self, _: &App) -> Option<bool> {
        (self.sort.col == Col::Num).then_some(self.sort.desc)
    }

    fn by_state(&self, _: &App) -> bool {
        self.grouped_by == GroupBy::Status
    }

    fn show_queue(m: &mut AppModel, cx: &mut Context<AppModel>) {
        let Sort { col, desc, then } = Sort::default();
        m.edit_layout(|l| (l.classic.sort, l.classic.then) = ((col, desc), then), cx);
    }
}
