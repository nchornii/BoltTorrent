//! The model's part of toasts (`views::toasts` draws them): which are out, what joins what, and
//! their clock.
//!
//! * **One thing, one toast.** The same words again are the toast that is out already, its clock
//!   begun anew (an error counts them, «×3»). Several of one topic are one toast that tells of all
//!   of them (`toast_joined`: «Добавлено: Ubuntu» grows into «Добавлено раздач: 5»), and a state
//!   that changed again replaces what was said of it (`toast_instead`).
//! * **Nobody's back is turned.** The clock stands still while the pointer is over a toast and
//!   while the window is out of sight, and goes on from what was left. A power countdown never
//!   waits: it is a real deadline.
//! * **An error is read first.** It stays until it is closed, and plain notes make room for it,
//!   not the other way round.

use std::time::{Duration, Instant};

use gpui_kit::{App, AsyncApp, Context, WeakEntity};

use crate::{
    i18n::Lf,
    model::{AppModel, Toast, ToastAction, ToastTone},
};

/// As many stand at once; more only while all of them are errors.
pub const MOST: usize = 3;
const MOST_ERRORS: usize = 5;
/// How often a clock that stands still is looked at.
const HELD_LOOK: Duration = Duration::from_millis(250);

/// What keeps the toasts' clock (`AppModel::toast_clock`).
#[derive(Default)]
pub struct ToastClock {
    /// The pointer is over them.
    over: bool,
    /// Since when they stand still.
    since: Option<Instant>,
}

impl Toast {
    /// How much of its time is over.
    pub fn spent(&self, clock: &ToastClock, cx: &App) -> Duration {
        let now = cx.background_executor().now();
        let until = match clock.since {
            Some(held) if self.power.is_none() => held,
            _ => now,
        };
        until.saturating_duration_since(self.since)
    }

    /// Says the same as these words would.
    fn same(&self, text: &str, tone: ToastTone) -> bool {
        self.text == text
            && self.tone == tone
            && self.action.is_none()
            && self.power.is_none()
            && self.awards.is_empty()
    }
}

/// «Добавлено: Ubuntu 24.04», «Добавлено раздач: 5»: for `toast_joined`.
pub fn added_words(names: &[String]) -> String {
    match names {
        [one] => Lf!("Added: {one}", "Добавлено: {one}"),
        many => Lf!("Torrents added: {many}", "Добавлено раздач: {many}", many = many.len()),
    }
}

impl AppModel {
    /// Shows a toast; `ttl` seconds (None: 4, 8 with a button; errors stay until closed). The
    /// same words again are the same toast. Returns its id.
    pub fn toast(
        &mut self,
        text: impl Into<String>,
        tone: ToastTone,
        ttl: Option<u32>,
        action: Option<ToastAction>,
        cx: &mut Context<Self>,
    ) -> u64 {
        let text = text.into();
        if action.is_none()
            && let Some(t) = self.toasts.iter_mut().find(|t| t.same(&text, tone))
        {
            t.times += 1;
            t.since = cx.background_executor().now();
            let id = t.id;
            cx.notify();
            return id;
        }
        self.new_toast(text, tone, ttl, action, cx)
    }

    /// [`AppModel::toast`] with nothing to press, for as long as such a one stays.
    pub fn say(&mut self, text: impl Into<String>, tone: ToastTone, cx: &mut Context<Self>) -> u64 {
        self.toast(text, tone, None, None, cx)
    }

    /// A toast that tells of one more `item` of a `topic`: while the topic's toast is out it is
    /// that one, its words made anew of all its items by `say`, its clock begun anew, its button
    /// this one. `say` gets the items in the order they came, never none.
    #[allow(clippy::too_many_arguments)]
    pub fn toast_joined(
        &mut self,
        topic: &'static str,
        item: impl Into<String>,
        tone: ToastTone,
        ttl: Option<u32>,
        action: Option<ToastAction>,
        say: impl Fn(&[String]) -> String,
        cx: &mut Context<Self>,
    ) -> u64 {
        let item = item.into();
        let now = cx.background_executor().now();
        let out = self.toasts.iter_mut().find(|t| t.topic == Some(topic) && t.tone == tone);
        if let Some(t) = out {
            t.items.push(item);
            t.text = say(&t.items);
            t.action = action;
            t.since = now;
            let id = t.id;
            cx.notify();
            return id;
        }
        let items = vec![item];
        let id = self.new_toast(say(&items), tone, ttl, action, cx);
        if let Some(t) = self.toasts.iter_mut().find(|t| t.id == id) {
            t.topic = Some(topic);
            t.items = items;
        }
        id
    }

    /// A toast about something that has one state: what was said of the `topic` before is not
    /// so any more, and this stands in its place.
    pub fn toast_instead(
        &mut self,
        topic: &'static str,
        text: impl Into<String>,
        tone: ToastTone,
        ttl: Option<u32>,
        action: Option<ToastAction>,
        cx: &mut Context<Self>,
    ) -> u64 {
        let last = |items: &[String]| items.last().cloned().unwrap_or_default();
        self.toast_joined(topic, text, tone, ttl, action, last, cx)
    }

    /// What was said of the topic is not so any more.
    pub fn dismiss_topic(&mut self, topic: &'static str, cx: &mut Context<Self>) {
        let of: Vec<u64> =
            self.toasts.iter().filter(|t| t.topic == Some(topic)).map(|t| t.id).collect();
        for id in of {
            self.dismiss(id, cx);
        }
    }

    fn new_toast(
        &mut self,
        text: String,
        tone: ToastTone,
        ttl: Option<u32>,
        action: Option<ToastAction>,
        cx: &mut Context<Self>,
    ) -> u64 {
        self.next_toast += 1;
        let id = self.next_toast;
        let ttl = ttl.unwrap_or(match tone {
            ToastTone::Error => 0,
            _ if action.is_some() => 8,
            _ => 4,
        });
        self.toasts.push(Toast {
            id,
            text,
            tone,
            action,
            born: Instant::now(),
            since: cx.background_executor().now(),
            ttl,
            times: 1,
            topic: None,
            items: Vec::new(),
            power: None,
            awards: Vec::new(),
            icon: None,
        });
        self.make_room();
        if ttl > 0 {
            self.run_clock(id, cx);
        }
        cx.notify();
        id
    }

    /// More than `MOST` stand: the oldest plain note goes, then the oldest with a button. An
    /// error goes only for other errors, a countdown with its Cancel never, and neither does the
    /// one that has just come.
    fn make_room(&mut self) {
        while self.toasts.len() > MOST {
            let old = &self.toasts[..self.toasts.len() - 1];
            let note = |t: &Toast| t.tone != ToastTone::Error && t.power.is_none();
            let i = (old.iter())
                .position(|t| note(t) && t.action.is_none())
                .or_else(|| old.iter().position(note))
                .or_else(|| {
                    (old.len() >= MOST_ERRORS)
                        .then(|| old.iter().position(|t| t.power.is_none()))
                        .flatten()
                });
            let Some(i) = i else { return };
            self.toasts.remove(i);
        }
    }

    fn run_clock(&self, id: u64, cx: &mut Context<Self>) {
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                let Ok(Some(left)) = this.update(cx, |m, cx| m.toast_left(id, cx)) else {
                    return;
                };
                if left.is_zero() {
                    let _ = this.update(cx, |m, cx| m.dismiss(id, cx));
                    return;
                }
                cx.background_executor().timer(left).await;
            }
        })
        .detach();
    }

    /// What is left of a toast's time; None once it is gone.
    fn toast_left(&self, id: u64, cx: &App) -> Option<Duration> {
        let t = self.toasts.iter().find(|t| t.id == id)?;
        let left =
            Duration::from_secs(u64::from(t.ttl)).saturating_sub(t.spent(&self.toast_clock, cx));
        let held = self.toast_clock.since.is_some() && t.power.is_none();
        Some(if held { HELD_LOOK } else { left })
    }

    /// The pointer came over the toasts, or left them.
    pub fn toasts_under_pointer(&mut self, over: bool, cx: &mut Context<Self>) {
        if self.toast_clock.over != over {
            self.toast_clock.over = over;
            self.set_toast_clock(cx);
        }
    }

    /// Stops the clock or lets it go on, as the pointer and the window say now.
    pub(crate) fn set_toast_clock(&mut self, cx: &mut Context<Self>) {
        let now = cx.background_executor().now();
        let hold = self.toast_clock.over || !self.shown;
        match (hold, self.toast_clock.since) {
            (true, None) => self.toast_clock.since = Some(now),
            (false, Some(held)) => {
                self.toast_clock.since = None;
                for t in self.toasts.iter_mut().filter(|t| t.power.is_none()) {
                    t.since += now.saturating_duration_since(held.max(t.since));
                }
            }
            _ => return,
        }
        cx.notify();
    }

    pub fn dismiss(&mut self, id: u64, cx: &mut Context<Self>) {
        self.toasts.retain(|t| t.id != id);
        if self.countdown == Some(id) {
            self.countdown = None;
        }
        if self.after_toast == Some(id) {
            self.after_toast = None;
        }
        cx.notify();
    }

    /// Esc with nothing else to close: the newest toast goes. Not a power countdown: without its
    /// Cancel the computer would go down unannounced.
    pub(crate) fn dismiss_newest(&mut self, cx: &mut Context<Self>) -> bool {
        let newest = self.toasts.iter().rev().find(|t| t.power.is_none()).map(|t| t.id);
        if let Some(id) = newest {
            self.dismiss(id, cx);
        }
        newest.is_some()
    }

    /// Runs a toast's button and closes the toast.
    pub fn run_toast_action(&mut self, id: u64, cx: &mut Context<Self>) {
        let action = self
            .toasts
            .iter()
            .find(|t| t.id == id)
            .and_then(|t| t.action.clone());
        if let Some(a) = action {
            (a.run)(self, cx);
        }
        self.dismiss(id, cx);
    }
}
