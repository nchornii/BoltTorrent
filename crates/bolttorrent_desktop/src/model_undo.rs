//! The model's part of bringing back torrents just removed from the list (`Engine::bring_back`
//! keeps them for `KEPT_FOR`): the toast with «Вернуть», Ctrl+Z, the palette's line.
//!
//! Torrents removed while the toast of the last removal is still out join it, and come back with
//! it: Del, Del, Del is one removal to the hand that did it.

use std::{
    time::{Duration, Instant},
};

use gpui_kit::{AsyncApp, Context, WeakEntity};

use crate::views::after::After as _;
use crate::{
    i18n::{L, Lf},
    model::{AppModel, ToastAction, ToastTone},
};

/// The toast's topic, and how long its button stands, in seconds.
const TOPIC: &str = "removed";
const STANDS: u32 = 10;
/// The engine's own time (`bolttorrent_core::KEPT_FOR`) less a little, so that an offer still
/// made is one that works.
const OFFERED: Duration =
    Duration::from_secs(bolttorrent_core::KEPT_FOR.as_secs() - 10);

/// Torrents removed together: their hashes with their names, in the order they went.
pub struct Gone {
    pub of: Vec<(String, String)>,
    at: Instant,
    /// The toast that offers them back.
    toast: u64,
}

/// «Убрано: Ubuntu 24.04», «Убрано раздач: 5».
pub fn removed_words(names: &[String]) -> String {
    match names {
        [one] => Lf!("Removed: {one}", "Убрано: {one}"),
        many => Lf!("Torrents removed: {many}", "Убрано раздач: {many}", many = many.len()),
    }
}

impl AppModel {
    /// These torrents left the list, their files stay: says so, with the way back.
    pub fn removed(&mut self, of: Vec<(String, String)>, cx: &mut Context<Self>) {
        if of.is_empty() {
            return;
        }
        let now = cx.background_executor().now();
        self.gone.retain(|g| now.saturating_duration_since(g.at) < OFFERED);
        let out = |m: &Self, id: u64| m.toasts.iter().any(|t| t.id == id);
        let joined = self.gone.last().is_some_and(|g| out(self, g.toast));
        if !joined {
            self.gone.push(Gone { of: Vec::new(), at: now, toast: 0 });
        }
        let mut id = 0;
        for (hash, name) in of {
            let back = ToastAction::new(L("Bring back", "Вернуть"), |m, cx| {
                if !m.bring_last_back(cx) {
                    let what = L("Couldn't bring it back", "Не удалось вернуть");
                    m.failed(what, &anyhow::anyhow!("It is not kept any more. Add it again"), cx);
                }
            });
            let (tone, words) = (ToastTone::Info, removed_words);
            id = self.toast_joined(TOPIC, name.clone(), tone, Some(STANDS), Some(back), words, cx);
            if let Some(g) = self.gone.last_mut() {
                g.of.push((hash, name));
            }
        }
        if let Some(g) = self.gone.last_mut() {
            (g.at, g.toast) = (now, id);
        }
        if let Some(t) = self.toasts.iter_mut().find(|t| t.id == id) {
            t.icon = Some("trash");
        }
        // The toast's clock stands still while the window is away or the pointer is over it, the
        // engine's does not: an offer that has run out goes.
        cx.after_time(OFFERED, move |m, cx| {
            let now = cx.background_executor().now();
            let over = |g: &Gone| now.saturating_duration_since(g.at) >= OFFERED;
            if m.gone.iter().any(|g| g.toast == id && over(g)) {
                m.gone.retain(|g| !over(g));
                m.dismiss(id, cx);
            }
        }).detach();
    }

    /// What «Вернуть» and Ctrl+Z would bring back now: the last removal, while the engine keeps
    /// it.
    pub fn last_gone(&self, cx: &gpui_kit::App) -> Option<&Gone> {
        let now = cx.background_executor().now();
        (self.gone.last()).filter(|g| now.saturating_duration_since(g.at) < OFFERED)
    }

    /// Brings the last removal back. False: there is none.
    pub fn bring_last_back(&mut self, cx: &mut Context<Self>) -> bool {
        if self.last_gone(cx).is_none() {
            return false;
        }
        let Some(g) = self.gone.pop() else { return false };
        self.dismiss(g.toast, cx);
        let call = self.backend().bring_back(g.of.iter().map(|(h, _)| h.clone()).collect());
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let what = L("Couldn't bring it back", "Не удалось вернуть");
            let batch = match call.await {
                Ok(batch) => batch,
                Err(e) => {
                    let _ = this.update(cx, |m, cx| m.failed(what, &e, cx));
                    return;
                }
            };
            if let Some((hash, why)) = batch.failed.first() {
                let name = g.of.iter().find(|(h, _)| h == hash).map(|(_, n)| n.as_str());
                let text = some_stayed(name.unwrap_or(hash), why, batch.done.len(), g.of.len());
                let _ = this.update(cx, |m, cx| {
                    m.say(text, ToastTone::Error, cx);
                });
            }
            // They stand where they stood, picked and in sight: the list tells the rest.
            for _ in 0..40 {
                let seen = this.update(cx, |m, cx| m.show_again(&batch.done, cx));
                if seen.unwrap_or(true) {
                    return;
                }
                cx.background_executor().timer(Duration::from_millis(50)).await;
            }
        })
        .detach();
        true
    }

    /// Picks torrents that came back, once the engine's list has them.
    fn show_again(&mut self, hashes: &[String], cx: &mut Context<Self>) -> bool {
        let Some(first) = hashes.first() else { return true };
        if hashes.iter().any(|h| self.torrent(h).is_none()) {
            return false;
        }
        match hashes {
            [one] => self.select(Some(one.clone()), cx),
            many => self.set_picked(many.to_vec(), cx),
        }
        self.reveal_row = Some(first.clone());
        cx.notify();
        true
    }
}

/// What did not come back, and why: «Не удалось вернуть «Ubuntu»: …», «Вернулись 4 из 5. …».
fn some_stayed(name: &str, why: &str, back: usize, of: usize) -> String {
    let why = crate::present::after_colon(&crate::present::engine_text(why));
    let why = why.trim_end_matches(crate::i18n::STOPS);
    match of {
        1 => Lf!("Couldn't bring back “{name}”: {why}.", "Не удалось вернуть «{name}»: {why}."),
        _ => Lf!(
            "{back} of {of} are back. “{name}”: {why}.",
            "Вернулись {back} из {of}. «{name}»: {why}.",
        ),
    }
}
