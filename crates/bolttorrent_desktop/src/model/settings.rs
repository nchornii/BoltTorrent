//! Changes of the app's and the engine's settings: shown at once, saved one after another, taken back when
//! a save fails.

use super::*;
use crate::views::after::After as _;

/// Which changes of the engine's settings go one after another: the engine runs calls side by
/// side, and the older of two could land last. The options go apart from the rest, because a
/// blocklist behind a slow address may take minutes to load.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lane {
    Settings,
    Options,
}

/// The answer to a change sent: whether it was saved. May be left unread.
pub struct Saving(oneshot::Receiver<bool>);

impl Saving {
    pub async fn ok(self) -> bool {
        self.0.await.unwrap_or(false)
    }
}

/// A change of the engine's settings no snapshot shows yet (`AppModel::engine_now`).
pub(super) struct EngineEdit {
    pub(super) id: u64,
    lane: Lane,
    pub(super) shown: Box<dyn Fn(&mut EngineSettings)>,
    /// Snapshots that came since the engine took it; None while it is on its way.
    pub(super) seen: Option<u8>,
}

/// A change the engine took stays on top of the snapshots for at most this many: by then they
/// have it, or the engine tidied what was typed.
const EDIT_SNAPSHOTS: u8 = 4;

/// Builds a full `EngineOptions` snapshot payload for `set_engine_options`.
fn engine_options_of(s: &EngineSettings) -> EngineOptions {
    EngineOptions {
        peer_limit_global: s.peer_limit_global,
        peer_limit_default: s.peer_limit_default,
        max_active_seeds: s.max_active_seeds,
        default_seed_time_mins: s.default_seed_time_mins,
        move_completed_to: s.move_completed_to.clone(),
        blocklist: s.blocklist.clone(),
        intake_proxy: s.intake_proxy.clone(),
    }
}

impl AppModel {
    /// Toggles `Full` <-> `Quiet` upload speed cap and shows a confirmation toast.
    pub fn toggle_quiet(&mut self, cx: &mut Context<Self>) {
        let Some(s) = self.snap.as_deref() else {
            return;
        };
        let next = match s.settings.speed_mode {
            SpeedMode::Full => SpeedMode::Quiet,
            SpeedMode::Quiet => SpeedMode::Full,
        };
        let quiet_bps = u64::from(s.settings.quiet_up_kib()) * 1024;
        let call = self.backend.set_speed_mode(next);
        let task = self.act(
            L(
                "Couldn't switch upload speed mode",
                "Не удалось переключить режим скорости отдачи",
            ),
            call,
            cx,
        );
        let text = match next {
            SpeedMode::Quiet => Lf!(
                "Quiet mode on (upload capped at {speed})",
                "Тихий режим включён (отдача до {speed})",
                speed = speed(quiet_bps),
            ),
            SpeedMode::Full => L(
                "Full upload speed restored",
                "Полная скорость отдачи восстановлена",
            ).to_owned(),
        };
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if task.await.is_some() {
                let _ = this.update(cx, |m, cx| {
                    m.toast_instead("speed", text, ToastTone::Info, None, None, cx)
                });
            }
        })
        .detach();
    }

    /// The speed menu: the limit of the upload (`up`) or of the download, KiB/s; None: no limit.
    /// What is picked works at once: Quiet mode, when it holds this direction now, ends.
    pub fn set_speed_limit(&mut self, up: bool, kib: Option<u32>, cx: &mut Context<Self>) {
        let Some(s) = self.engine_now() else {
            return;
        };
        let (u, d) = if up {
            (kib, s.download_limit_kib)
        } else {
            (s.upload_limit_kib, kib)
        };
        let ends = s.speed_mode == SpeedMode::Quiet && (up || s.alt.down_kib.is_some());
        self.save_engine_settings(
            Lane::Settings,
            L(
                "Couldn't change the speed limits",
                "Не удалось сменить пределы скорости",
            ),
            move |s| {
                (s.upload_limit_kib, s.download_limit_kib) = (u, d);
                if ends {
                    s.speed_mode = SpeedMode::Full;
                }
            },
            move |b| {
                let limits = b.set_limits(u, d);
                let full = ends.then(|| b.set_speed_mode(SpeedMode::Full));
                Box::pin(async move {
                    limits.await?;
                    match full {
                        Some(full) => full.await,
                        None => Ok(()),
                    }
                })
            },
            cx,
        );
    }

    /// Serialises app-settings changes, updating optimistically and rolling back to the last
    /// server-confirmed copy if a save fails. The answer says whether they were saved.
    /// The limit set one way: of these torrents while they have the same one, or, with none,
    /// of everything.
    pub fn limit_of(&self, up: bool, torrents: &[String]) -> Option<u32> {
        if torrents.is_empty() {
            // Not what Quiet mode holds it to: a speed typed here is for the time after it.
            let s = self.engine_now()?;
            return if up { s.upload_limit_kib } else { s.download_limit_kib };
        }
        let own = |h: &String| self.torrent(h).and_then(|t| if up { t.up_limit_kib } else { t.down_limit_kib });
        let first = own(torrents.first()?);
        first.filter(|_| torrents.iter().all(|h| own(h) == first))
    }

    /// The limit of these torrents alone, one way; the other and the peers stay as they are.
    pub fn set_own_limit(&mut self, torrents: Vec<String>, up: bool, kib: Option<u32>, cx: &mut Context<Self>) {
        let keep: HashMap<String, _> = torrents
            .into_iter()
            .filter_map(|h| self.torrent(&h).map(|t| (t.up_limit_kib, t.down_limit_kib, t.peer_limit)).map(|l| (h, l)))
            .collect();
        crate::views::list::actions::bulk_in(
            self,
            L(
                "Couldn't change the speed limits",
                "Не удалось сменить пределы скорости",
            ),
            keep.keys().cloned().collect(),
            move |b, h| {
                let (u, d, peers) = keep[h];
                let (u, d) = if up { (kib, d) } else { (u, kib) };
                b.set_torrent_limits(h, u, d, peers)
            },
            None,
            cx,
        );
    }

    /// The speeds the menus offer from now on.
    pub fn save_speeds(&mut self, lists: crate::api::SpeedLists, cx: &mut Context<Self>) {
        let what = L("Couldn't save the speeds", "Не удалось сохранить скорости");
        self.save_app_settings(what, |a| a.behaviour.speeds = lists.tidied(), cx);
    }

    pub fn save_app_settings(
        &mut self,
        what: impl Into<String>,
        edit: impl FnOnce(&mut AppSettings),
        cx: &mut Context<Self>,
    ) -> Saving {
        let (tx, saved) = oneshot::channel();
        let Some(mut next) = self.app.clone() else {
            return Saving(saved);
        };
        edit(&mut next);
        crate::format::set_eta_seconds(next.eta_seconds);
        self.app = Some(next);
        self.app_dirty = true;
        self.pending_app_what = what.into();
        self.app_waiting.push(tx);
        cx.notify();
        self.flush_app_settings(cx);
        Saving(saved)
    }

    /// The app's settings were changed somewhere else (the Web UI, the local API): they are read
    /// again, so that the window shows them and does not save the old ones over them. A save on
    /// its way reads them itself when it is over.
    pub fn refresh_app_settings(&mut self, cx: &mut Context<Self>) {
        if self.app_in_flight || self.app_dirty {
            return;
        }
        let call = self.backend.app_settings();
        cx.after_ok(call, move |m, fresh, cx| {
            if m.app_in_flight || m.app_dirty || m.app.as_ref() == Some(&fresh) {
                return;
            }
            crate::format::set_eta_seconds(fresh.eta_seconds);
            m.confirmed_app = Some(fresh.clone());
            m.app = Some(fresh);
            cx.notify();
        });
    }

    /// What the computer does once every download is done, from any of the places that choose
    /// it (the queue tile's menu, the side panel, Classic's menu, the palette). Sleep, shut
    /// down and quit are said in a toast with «Отменить», which puts back the choice before: a
    /// stray click must not leave the computer to switch itself off unnoticed.
    pub fn set_after_done(&mut self, v: AfterDone, cx: &mut Context<Self>) {
        let before = self.app.as_ref().map_or(AfterDone::Nothing, |a| a.after_done);
        if before == v {
            return;
        }
        self.store_after_done(v, cx);
        if let Some(id) = self.after_toast.take() {
            self.dismiss(id, cx);
        }
        let text = match v {
            AfterDone::Nothing => return,
            AfterDone::Sleep => L(
                "When everything is downloaded, the computer will go to sleep",
                "Когда всё скачается, компьютер уснёт",
            ),
            AfterDone::Shutdown => L(
                "When everything is downloaded, the computer will shut down",
                "Когда всё скачается, компьютер выключится",
            ),
            AfterDone::Quit => L(
                "When everything is downloaded, BoltTorrent will quit",
                "Когда всё скачается, BoltTorrent закроется",
            ),
        };
        let undo = ToastAction::undo(move |m, cx| {
            m.after_toast = None;
            m.store_after_done(before, cx);
        });
        let id = self.toast(text, ToastTone::Info, Some(8), Some(undo), cx);
        self.after_toast = Some(id);
    }

    fn store_after_done(&mut self, v: AfterDone, cx: &mut Context<Self>) {
        self.save_app_settings(
            L(
                "Couldn't save the setting",
                "Не удалось сохранить настройку",
            ),
            move |app| app.after_done = v,
            cx,
        );
    }

    /// The after-done toast on screen, if any (tests).
    #[cfg(test)]
    pub fn after_toast(&self) -> Option<&Toast> {
        self.after_toast
            .and_then(|id| self.toasts.iter().find(|t| t.id == id))
    }

    fn flush_app_settings(&mut self, cx: &mut Context<Self>) {
        if self.app_in_flight || !self.app_dirty {
            return;
        }
        let Some(sending) = self.app.clone() else {
            self.app_dirty = false;
            return;
        };
        self.app_dirty = false;
        self.app_in_flight = true;
        self.app_sent = std::mem::take(&mut self.app_waiting);
        let what = self.pending_app_what.clone();
        // Only what was changed here goes: the Web UI may have changed the rest meanwhile.
        let base = self.confirmed_app.clone().unwrap_or_else(|| sending.clone());
        let backend = self.backend.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let res = backend.edit_app_settings(base, sending.clone()).await;
            // Read back after a failure too: a part may have been saved (the settings were, the
            // entry of "Start with Windows" was not).
            let fresh = backend.app_settings().await.ok();
            let _ = this.update(cx, |m, cx| {
                m.app_in_flight = false;
                let ok = res.is_ok();
                for waits in m.app_sent.drain(..) {
                    let _ = waits.send(ok);
                }
                match res {
                    // Changed here again meanwhile: the next save is what differs from this one,
                    // not from what the Web UI may have saved since.
                    Ok(()) if m.app_dirty => {
                        m.confirmed_app = Some(sending);
                        m.flush_app_settings(cx);
                    }
                    Ok(()) => {
                        let confirmed = fresh.unwrap_or(sending);
                        m.confirmed_app = Some(confirmed.clone());
                        m.app = Some(confirmed);
                    }
                    Err(e) => {
                        if let Some(fresh) = fresh {
                            m.confirmed_app = Some(fresh);
                        }
                        m.app_dirty = false;
                        m.app = m.confirmed_app.clone();
                        for waits in m.app_waiting.drain(..) {
                            let _ = waits.send(false);
                        }
                        m.failed(&what, &e, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }

    /// The engine's settings as the last snapshot has them, with every change made here since on
    /// top. Settings shows these and builds the next change on them: two changes made close
    /// together (while a session restarts, say) keep each other.
    pub fn engine_now(&self) -> Option<EngineSettings> {
        let mut s = self.snap.as_deref()?.settings.clone();
        for e in &self.engine_edits {
            (e.shown)(&mut s);
        }
        Some(s)
    }

    /// How many changes are not in a snapshot yet.
    #[cfg(test)]
    pub fn engine_edits_left(&self) -> usize {
        self.engine_edits.len()
    }

    /// The engine options as the next save will build on them.
    pub fn engine_options_now(&self) -> Option<EngineOptions> {
        self.engine_now().map(|s| engine_options_of(&s))
    }

    /// Sends a change of the engine's settings after those of its lane still on their way.
    /// `shown` is the change as `engine_now` has it until a snapshot does. The answer says
    /// whether the engine took it; a refusal is told in a toast and the change is dropped.
    pub fn save_engine_settings(
        &mut self,
        lane: Lane,
        what: impl Into<String>,
        shown: impl Fn(&mut EngineSettings) + 'static,
        call: impl FnOnce(&dyn Backend) -> Call<()> + 'static,
        cx: &mut Context<Self>,
    ) -> Saving {
        self.engine_edit_id += 1;
        let id = self.engine_edit_id;
        self.engine_edits.push(EngineEdit {
            id,
            lane,
            shown: Box::new(shown),
            seen: None,
        });
        let what = what.into();
        let (tx, saved) = oneshot::channel();
        let (over, turn) = oneshot::channel();
        let before = self.engine_turn[lane as usize].replace(turn);
        let backend = self.backend.clone();
        cx.notify();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if let Some(before) = before {
                let _ = before.await;
            }
            let res = call(backend.as_ref()).await;
            drop(over);
            let _ = tx.send(res.is_ok());
            let _ = this.update(cx, |m, cx| {
                match res {
                    Ok(()) => {
                        if let Some(e) = m.engine_edits.iter_mut().find(|e| e.id == id) {
                            e.seen = Some(0);
                        }
                    }
                    Err(e) => {
                        m.engine_edits.retain(|e| e.id != id);
                        m.failed(&what, &e, cx);
                    }
                }
                cx.notify();
            });
        })
        .detach();
        Saving(saved)
    }

    /// A snapshot came: the changes it has go.
    pub(super) fn settle_engine_edits(&mut self) {
        if self.engine_edits.is_empty() {
            return;
        }
        for e in &mut self.engine_edits {
            if let Some(n) = &mut e.seen {
                *n = n.saturating_add(1);
            }
        }
        let taken = self.engine_edits.iter().all(|e| e.seen.is_some());
        if taken && self.engine_now().as_ref() == self.snap.as_deref().map(|s| &s.settings) {
            self.engine_edits.clear();
            return;
        }
        // In order: without its newer ones an older change would show through again.
        let mut held = Vec::new();
        self.engine_edits.retain(|e| {
            let keep = held.contains(&e.lane) || e.seen.is_none_or(|n| n < EDIT_SNAPSHOTS);
            if keep {
                held.push(e.lane);
            }
            keep
        });
    }

    /// The engine options with a change on top, sent whole.
    pub fn save_engine_options(
        &mut self,
        what: impl Into<String>,
        edit: impl FnOnce(&mut EngineOptions),
        cx: &mut Context<Self>,
    ) -> Saving {
        let Some(mut opts) = self.engine_options_now() else {
            return Saving(oneshot::channel().1);
        };
        edit(&mut opts);
        let next = opts.clone();
        self.save_engine_settings(
            Lane::Options,
            what,
            move |s| {
                s.peer_limit_global = opts.peer_limit_global;
                s.peer_limit_default = opts.peer_limit_default;
                s.max_active_seeds = opts.max_active_seeds;
                s.default_seed_time_mins = opts.default_seed_time_mins;
                s.move_completed_to = opts.move_completed_to.clone();
                s.blocklist = opts.blocklist.clone();
                s.intake_proxy = opts.intake_proxy.clone();
            },
            move |b| b.set_engine_options(next),
            cx,
        )
    }
}
