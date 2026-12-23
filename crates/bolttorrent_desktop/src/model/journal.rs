//! The engine's journal as the window has it, what the user cleared from it, and the notes about ranks.

use super::*;
use crate::views::after::After as _;

impl AppModel {
    pub(super) fn refresh_events(&mut self, rev: u64, cx: &mut Context<Self>) {
        self.events_rev = Some(rev);
        let call = self.backend.engine_events();
        cx.after(call, move |m, result, cx| match result {
            Ok((revision, rows)) if revision >= m.journal_rev => {
                m.journal_rev = revision;
                m.take_journal(rows);
                cx.notify();
            }
            Ok(_) => {}                    // An older read finished after a clear.
            Err(_) => m.events_rev = None, // Retry on the next snapshot.
        });
    }

    /// Clears rows of the engine's journal (`EngineEvent::id`, the ones shown when the user
    /// asked) from the lists: the window's Events, the side's journal, the torrents' «Журнал».
    /// Nothing is deleted: the charts, Health, «Что починить» and the awards go on counting
    /// them, and «Отменить» in the toast brings the rows back.
    pub fn hide_events(&mut self, ids: Vec<u64>, cx: &mut Context<Self>) {
        self.set_events_hidden(ids, true, cx);
    }

    fn set_events_hidden(&mut self, ids: Vec<u64>, hidden: bool, cx: &mut Context<Self>) {
        if ids.is_empty() {
            return;
        }
        let call = self.backend.hide_events(ids.clone(), hidden);
        let what = if hidden {
            L("Couldn't clear the log", "Не удалось очистить журнал")
        } else {
            L("Couldn't bring the entries back", "Не удалось вернуть записи")
        };
        let task = self.act(what, call, cx);
        cx.after_ok(task, move |m, rev, cx| {
            // At once, as the engine wrote it; a read that started before is dropped.
            let set: HashSet<u64> = ids.iter().copied().collect();
            for e in m.events.iter_mut().filter(|e| set.contains(&e.id)) {
                e.hidden = hidden;
            }
            m.journal_rev = m.journal_rev.max(rev);
            m.refresh_events(rev, cx);
            if hidden {
                let n = ids.len();
                let undo = ToastAction::undo(move |m, cx| {
                    m.set_events_hidden(ids.clone(), false, cx)
                });
                m.toast(cleared_text(n), ToastTone::Info, Some(8), Some(undo), cx);
            }
            cx.notify();
        });
    }

    /// Clears one entry of a torrent's «Журнал» from that tab (`prefs::JournalCleared`).
    pub fn clear_journal_entry(&mut self, hash: &str, key: JournalKey, cx: &mut Context<Self>) {
        self.change_journal_cleared(hash, |c| c.rows.push(key), 1, cx);
    }

    /// «Очистить всё» of a torrent's «Журнал»: every entry up to `upto` (the newest one shown,
    /// `n` of them) leaves that tab; the ones that come later show.
    pub fn clear_journal_upto(
        &mut self,
        hash: &str,
        upto: u64,
        n: usize,
        cx: &mut Context<Self>,
    ) {
        self.change_journal_cleared(
            hash,
            |c| c.upto = Some(c.upto.map_or(upto, |u| u.max(upto))),
            n,
            cx,
        );
    }

    /// `change` to what is cleared from `hash`'s «Журнал», `n` entries, with «Отменить» in the
    /// toast: it puts back what was cleared before.
    fn change_journal_cleared(
        &mut self,
        hash: &str,
        change: impl FnOnce(&mut JournalCleared),
        n: usize,
        cx: &mut Context<Self>,
    ) {
        let Some(added) = self.torrent(hash).map(|t| t.added_unix) else {
            return;
        };
        let was = self
            .prefs
            .journal_cleared
            .get(hash)
            .filter(|c| c.added == added)
            .cloned();
        let mut now = was.clone().unwrap_or(JournalCleared {
            added,
            ..Default::default()
        });
        change(&mut now);
        if self.keep_journal_cleared(hash, Some(now), cx) {
            let hash = hash.to_owned();
            let undo = ToastAction::undo(move |m, cx| {
                m.keep_journal_cleared(&hash, was.clone(), cx);
            });
            self.toast(cleared_text(n), ToastTone::Info, Some(8), Some(undo), cx);
        }
    }

    /// Writes what is cleared from the torrents' «Журнал», `hash`'s set to `cleared`. What no
    /// longer hides anything goes: torrents removed or added again, single entries under
    /// «Очистить всё» or let go of by the engine's journal (it keeps the last thousand).
    fn keep_journal_cleared(
        &mut self,
        hash: &str,
        cleared: Option<JournalCleared>,
        cx: &mut Context<Self>,
    ) -> bool {
        let mut all = self.prefs.journal_cleared.clone();
        match cleared {
            Some(c) => all.insert(hash.to_owned(), c),
            None => all.remove(hash),
        };
        if let Some(snap) = self.snap.as_deref() {
            all.retain(|h, c| {
                let Some(t) = snap
                    .torrents
                    .iter()
                    .find(|t| t.info_hash == *h && t.added_unix == c.added)
                else {
                    return false;
                };
                // The whole journal of the torrent, what is cleared included; until the
                // engine's journal came, its rows are not known.
                if self.journal_read {
                    let keys: Vec<JournalKey> =
                        crate::views::details::journal::entries(t, &self.events)
                            .iter()
                            .map(|e| e.key)
                            .collect();
                    c.settle(|k| keys.contains(k));
                }
                !c.is_empty()
            });
        }
        if !self.is_demo()
            && let Some(path) = &self.prefs_path
            && let Err(e) = crate::prefs::save_journal_cleared(path, &all)
        {
            self.failed(
                L("Couldn't clear the log", "Не удалось очистить журнал"),
                &e,
                cx,
            );
            return false;
        }
        self.prefs.journal_cleared = all;
        cx.notify();
        true
    }

    /// The engine's journal, newest first.
    pub(crate) fn take_journal(&mut self, events: Vec<EngineEvent>) {
        self.events = events;
        self.journal_read = true;
        // Only an adapter that was up can go or come back.
        let was_up = |e: &EngineEvent| {
            matches!(e.kind, EventKind::AdapterLost | EventKind::AdapterBack)
        };
        if self.events.iter().any(was_up) {
            self.note_air_worked();
        }
    }

    /// The small window and the panels in windows of their own are looked at without the main one.
    pub(super) fn tell_watched(&self, cx: &gpui_kit::App) {
        self.backend.set_watched(self.shown || cx.windows().len() > 1);
    }

    /// One note for the torrents that reached a new rank: those that come while it is still out
    /// join it, and those of the time the window was away wait until it is back. Settings →
    /// Notifications can turn it off.
    pub(super) fn tell_grown(&mut self, cx: &mut Context<Self>) {
        if !self.shown || self.grown.is_empty() {
            return;
        }
        let news = std::mem::take(&mut self.grown);
        let call = self.backend.alerts();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if call.await.is_ok_and(|a| a.show && a.ranks) {
                let _ = this.update(cx, |m, cx| m.grown_note(news, cx));
            }
        })
        .detach();
    }

    pub(super) fn grown_note(&mut self, news: Vec<Grown>, cx: &mut Context<Self>) {
        let mut list = match self.grown_toast.take() {
            Some((id, told)) if self.toasts.iter().any(|t| t.id == id) => {
                self.dismiss(id, cx);
                told
            }
            _ => Vec::new(),
        };
        // A torrent that grew twice in that time is named once, as it is now.
        list.retain(|g| !news.iter().any(|n| n.hash == g.hash));
        list.extend(news);
        let open = match list.as_slice() {
            [one] => {
                let hash = one.hash.clone();
                Some(ToastAction::new(L("Open", "Открыть"), move |m, cx| {
                    if m.torrent(&hash).is_some() {
                        m.open_details(Some(hash.clone()), Some(DetailsTab::Overview), cx);
                    }
                }))
            }
            _ => None,
        };
        let text = crate::miles::grown_text(&list);
        let top = list.iter().map(|g| g.rank).max();
        let id = self.toast(text, ToastTone::Ok, Some(9), open, cx);
        if let Some(t) = self.toasts.iter_mut().find(|t| t.id == id) {
            t.icon = top.map(Rank::icon);
        }
        self.grown_toast = Some((id, list));
    }
}
