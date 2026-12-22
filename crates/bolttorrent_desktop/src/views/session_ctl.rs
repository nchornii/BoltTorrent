//! The window's part of qBittorrent's session control and Behaviour: pausing the whole
//! session, the lock (Ctrl+Alt+L), confirmations before quitting and checking, the speeds in
//! the window's title, and how often the window takes the engine's figures. The state lives in
//! `AppModel::win`; the two dialogs are `dialogs::confirm` and `dialogs::lock`.

use std::{
    rc::Rc,
    time::Duration,
};
use web_time::Instant;

use gpui_kit::{App, Context, Entity, Window};

use crate::{
    api::{Snapshot, StateName, Torrent},
    format,
    i18n::{L, Lang, lang},
    model::{AppModel, Gate, SettingsSection, ToastRun, ToastTone},
    shell::Task,
};

/// A question the window asks before doing something (`dialogs::confirm`).
#[derive(Clone)]
pub struct Confirm {
    pub title: String,
    pub text: String,
    pub ok: String,
    pub danger: bool,
    pub run: ToastRun,
    /// A second way to go on, between Cancel and `ok`.
    pub other: Option<(String, ToastRun)>,
}

/// What was asked for while the window was locked: it goes on once the password is given, so
/// nothing opens under the lock and takes the keys meant for the password.
#[derive(Clone, Debug, PartialEq)]
pub enum Held {
    /// Files and links opened with BoltTorrent.
    Items(Vec<String>),
    /// A command of the tray or the taskbar that opens a dialog.
    Task(Task),
    /// Quitting, when "Ask before quitting" has a question to ask.
    Quit,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Leaving {
    #[default]
    No,
    /// As soon as no file is being moved or deleted.
    AfterMoves,
    Now,
}

#[derive(Default)]
pub struct WindowState {
    /// The lock is on: the window shows only its password box.
    pub locked: bool,
    /// What waits for the password, in the order it came.
    pub held: Vec<Held>,
    /// A panel in a window of its own is on screen (`popout::sync`).
    pub panels_up: bool,
    /// The open question, if any.
    pub confirm: Option<Confirm>,
    /// When the window last took the engine's figures (the refresh interval).
    pub snap_at: Option<Instant>,
    /// Quitting, see `leave`.
    pub leaving: Leaving,
    /// The log opens on its Peers page, once (`--open logpeers`).
    pub logs_peers: bool,
}

/// Whether the session of the open tab (either in the merged one) is paused, as the engine
/// keeps it: also when no torrent waits for the pause (paused with nothing running).
pub fn session_paused(m: &AppModel) -> bool {
    m.backend().session_paused(m.scope())
}

/// Torrents that are downloading or seeding now (what "active" means when quitting).
pub fn active(list: &[Torrent]) -> usize {
    list.iter()
        .filter(|t| matches!(t.state, StateName::Downloading | StateName::Seeding))
        .count()
}

/// `active` over both networks: quitting stops them all, whichever tab is open.
pub fn active_now(m: &AppModel) -> usize {
    m.snap.as_deref().map_or(0, |s| active(&s.torrents))
}

/// Pauses or resumes the session of the open tab (both in the merged one).
pub fn pause<V: 'static>(model: &Entity<AppModel>, paused: bool, cx: &mut Context<V>) {
    model.update(cx, |m, cx| pause_in(m, paused, cx));
}

/// `pause` from inside the model (the palette).
pub fn pause_in(m: &mut AppModel, paused: bool, cx: &mut Context<AppModel>) {
    {
        let scope = m.scope();
        let call = m.backend().pause_session(scope, paused);
        let what = if paused {
            L(
                "Couldn't pause the session",
                "Не удалось приостановить сессию",
            )
        } else {
            L(
                "Couldn't resume the session",
                "Не удалось возобновить сессию",
            )
        };
        let task = m.act(what, call, cx);
        cx.spawn(
            async move |this: gpui_kit::WeakEntity<AppModel>, cx: &mut gpui_kit::AsyncApp| {
                let Some(n) = task.await else { return };
                let text = match (lang(), paused) {
                    (Lang::En, true) => format!("Session paused: {n} stopped"),
                    (Lang::En, false) => format!("Session resumed: {n} started again"),
                    (Lang::Ru, true) => format!("Сессия на паузе: остановлено {n}"),
                    (Lang::Ru, false) => format!("Сессия продолжена: снова запущено {n}"),
                };
                let _ = this.update(cx, |m, cx| {
                    m.toast(text, ToastTone::Ok, None, None, cx);
                });
            },
        )
        .detach();
    }
}

/// Pauses the open tab's session, or resumes it when it is paused.
pub fn toggle<V: 'static>(model: &Entity<AppModel>, cx: &mut Context<V>) {
    let paused = session_paused(model.read(cx));
    pause(model, !paused, cx);
}

/// Ctrl+Alt+L: locks the window, or, without a password yet, opens the page to set one.
pub fn lock<V: 'static>(model: &Entity<AppModel>, cx: &mut Context<V>) {
    model.update(cx, lock_in);
}

/// `lock` from inside the model (the palette).
pub fn lock_in(m: &mut AppModel, cx: &mut Context<AppModel>) {
    {
        let has = m
            .app
            .as_ref()
            .is_some_and(|a| a.behaviour.lock_hash.is_some());
        if has {
            set_locked(m, true, cx);
        } else {
            m.open_settings(true, Some(SettingsSection::General), cx);
            m.toast(
                L(
                    "Set a password for the lock first",
                    "Сначала задайте пароль для блокировки",
                )
                .to_owned(),
                ToastTone::Info,
                None,
                None,
                cx,
            );
        }
    }
}

pub fn set_locked(m: &mut AppModel, locked: bool, cx: &mut Context<AppModel>) {
    if m.win.locked == locked {
        return;
    }
    m.win.locked = locked;
    if locked {
        // The torrent in the add dialog goes back to those that wait: it comes again first.
        if let Some(Gate { kind, source: Some(s) }) = m.gate.take() {
            m.inbox.insert(0, (kind, s));
        }
        // Nothing of the window shows over the lock.
        m.close_all_dialogs(cx);
    }
    m.save_locked(locked);
    if let Some(t) = cx.try_global::<crate::tray::Tray>() {
        t.set_locked(locked);
    }
    if !locked {
        let held = std::mem::take(&mut m.win.held);
        if m.gate.is_none() && !m.inbox.is_empty() {
            m.open_gate(None, cx);
        }
        for h in &held {
            match h {
                Held::Items(items) => m.take_incoming(items, cx),
                Held::Task(task) => crate::app::apply_shell_task(*task, m, cx),
                Held::Quit => {}
            }
        }
        // Over whatever the rest opened.
        if held.contains(&Held::Quit) {
            ask_exit(m, cx);
        }
    }
    cx.notify();
}

/// Keeps `what` until the window is unlocked.
pub fn hold(m: &mut AppModel, what: Held, cx: &mut Context<AppModel>) {
    if !m.win.held.contains(&what) {
        m.win.held.push(what);
        cx.notify();
    }
}

/// Asks `c` (one question at a time: a new one replaces the old).
pub fn ask(m: &mut AppModel, c: Confirm, cx: &mut Context<AppModel>) {
    m.win.confirm = Some(c);
    cx.notify();
}

/// Whether quitting now should ask first: the option is on and something is active, or
/// BoltTorrent could not close at once.
pub fn exit_needs_asking(m: &AppModel) -> bool {
    m.backend().moves_running()
        || m.app.as_ref().is_some_and(|a| a.behaviour.confirm_exit) && active_now(m) > 0
}

/// Quits. While files are being moved or deleted BoltTorrent stays where it is, on the screen
/// or in the tray, and quits when that is over: without its window it would look closed, and the
/// next start would find it still there.
pub fn leave(m: &mut AppModel, cx: &mut Context<AppModel>) {
    if !m.backend().moves_running() {
        m.win.leaving = Leaving::Now;
        return cx.quit();
    }
    if m.win.leaving == Leaving::AfterMoves {
        return;
    }
    m.win.leaving = Leaving::AfterMoves;
    m.backend().hold_new_moves();
    m.toast(
        L(
            "BoltTorrent closes when the files are moved",
            "BoltTorrent закроется, когда перенесёт файлы",
        ),
        ToastTone::Info,
        Some(0),
        None,
        cx,
    );
    cx.spawn(
        async move |this: gpui_kit::WeakEntity<AppModel>, cx: &mut gpui_kit::AsyncApp| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(300))
                    .await;
                let wait = this.update(cx, |m, cx| {
                    let wait = m.backend().moves_running();
                    if !wait {
                        leave(m, cx);
                    }
                    wait
                });
                if !matches!(wait, Ok(true)) {
                    return;
                }
            }
        },
    )
    .detach();
}

/// The question before quitting while files are being moved or deleted.
fn exit_after_moves(run: ToastRun) -> Confirm {
    Confirm {
        title: L("Quit BoltTorrent?", "Закрыть BoltTorrent?").to_owned(),
        text: L(
            "Files are being moved or deleted now. BoltTorrent will close by itself when that is done.",
            "Сейчас переносятся или удаляются файлы. BoltTorrent закроется сам, когда закончит.",
        )
        .to_owned(),
        ok: L("Quit when done", "Выйти потом").to_owned(),
        danger: false,
        run,
        other: None,
    }
}

/// The question before quitting with `n` torrents active.
pub fn exit_question(n: usize, run: ToastRun) -> Confirm {
    Confirm {
        title: L("Quit BoltTorrent?", "Закрыть BoltTorrent?").to_owned(),
        text: match lang() {
            Lang::En => format!(
                "Torrents active now: {n}. Downloads and seeding stop until BoltTorrent starts again."
            ),
            Lang::Ru => format!(
                "Сейчас работают раздачи: {n}. Загрузка и раздача остановятся до следующего запуска."
            ),
        },
        ok: L("Quit", "Выйти").to_owned(),
        danger: true,
        run,
        other: None,
    }
}

/// Asks whether to quit; "Quit" quits. A locked window asks for its password first.
pub fn ask_exit(m: &mut AppModel, cx: &mut Context<AppModel>) {
    if m.win.locked {
        return hold(m, Held::Quit, cx);
    }
    let run: ToastRun = Rc::new(leave);
    let question = if m.backend().moves_running() {
        exit_after_moves(run)
    } else {
        exit_question(active_now(m), run)
    };
    ask(m, question, cx);
}

/// File → Quit and the like: quits, or asks first when the option says so.
pub fn quit<V: 'static>(model: &Entity<AppModel>, cx: &mut Context<V>) {
    if exit_needs_asking(model.read(cx)) {
        model.update(cx, ask_exit);
    } else {
        cx.quit();
    }
}

/// The question before checking files again, when the option asks for it; `go` checks.
pub fn recheck_question(n: usize, go: ToastRun) -> Confirm {
    Confirm {
        title: L("Check the files again?", "Проверить файлы заново?").to_owned(),
        text: match lang() {
            Lang::En => format!(
                "Torrents to check: {n}. Every piece is read and verified; a download stops while it is checked."
            ),
            Lang::Ru => format!(
                "Раздач к проверке: {n}. Каждый кусок будет прочитан и сверен; загрузка на это время встанет."
            ),
        },
        ok: L("Check", "Проверить").to_owned(),
        danger: false,
        run: go,
        other: None,
    }
}

/// The window's title: plain, or with the speeds in front (qBittorrent's "Show speed in
/// title bar").
pub fn title_text(m: &AppModel) -> String {
    if m.win.leaving == Leaving::AfterMoves {
        return L(
            "BoltTorrent · closes when the files are moved",
            "BoltTorrent · закроется, когда перенесёт файлы",
        )
        .to_owned();
    }
    let on = m.app.as_ref().is_some_and(|a| a.behaviour.speed_in_title);
    match (&m.snap, on) {
        (Some(s), true) => match lang() {
            Lang::En => format!(
                "[D: {}, U: {}] BoltTorrent",
                format::speed(s.down_bps),
                format::speed(s.up_bps)
            ),
            Lang::Ru => format!(
                "[П: {}, О: {}] BoltTorrent",
                format::speed(s.down_bps),
                format::speed(s.up_bps)
            ),
        },
        _ => "BoltTorrent".to_owned(),
    }
}

/// Gives the window (and its taskbar button) the title of `title_text`, when it changed.
pub fn sync_title(window: &mut Window, model: &Entity<AppModel>, cx: &mut App) {
    // A Mac's window shows no title: the speeds stand beside the icon in the menu bar
    // (`sync_beside`).
    let want = if cfg!(target_os = "macos") {
        "BoltTorrent".to_owned()
    } else {
        title_text(model.read(cx))
    };
    let last = window.use_keyed_state("window-title", cx, |_, _| String::new());
    if *last.read(cx) != want {
        window.set_window_title(&want);
        last.update(cx, |s, _| *s = want);
    }
}

/// «Speeds in the menu bar» of a Mac reaches its icon there, the window being open or not.
#[cfg(target_os = "macos")]
pub fn sync_beside(m: &AppModel, cx: &App) {
    if let Some(tray) = cx.try_global::<crate::tray::Tray>() {
        tray.set_beside(m.app.as_ref().is_some_and(|a| a.behaviour.speed_in_title));
    }
}

/// Whether a snapshot arriving at `now` is taken, with `every_ms` between two (the engine
/// sends one each 500 ms, so the default takes them all).
pub fn take_snapshot(last: &mut Option<Instant>, every_ms: u32, now: Instant) -> bool {
    // A little slack: the engine's half seconds are not exact.
    let every = Duration::from_millis(u64::from(every_ms).saturating_sub(60));
    if last.is_some_and(|t| now.duration_since(t) < every) {
        return false;
    }
    *last = Some(now);
    true
}

/// Whether `new` says more than figures that moved: settings, the state of a network, a torrent
/// that came, went or changed its state or its own options. Such a snapshot is shown whatever
/// the interval.
pub fn tells_news(old: &Snapshot, new: &Snapshot) -> bool {
    old.settings != new.settings
        || old.link != new.link
        || old.intake_link != new.intake_link
        || old.notice != new.notice
        || old.torrents.len() != new.torrents.len()
        || old.torrents.iter().zip(&new.torrents).any(|(a, b)| {
            a.info_hash != b.info_hash
                || a.state != b.state
                || a.pause_reason != b.pause_reason
                || a.name != b.name
                || a.category != b.category
                || a.tags != b.tags
                || a.error != b.error
                || a.share != b.share
                || a.forced != b.forced
                || a.super_seeding != b.super_seeding
                || a.sequential != b.sequential
                || a.first_last_pieces != b.first_last_pieces
                || a.auto_tmm != b.auto_tmm
                || a.folder != b.folder
                || (a.up_limit_kib, a.down_limit_kib, a.peer_limit)
                    != (b.up_limit_kib, b.down_limit_kib, b.peer_limit)
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{api::Kind, views::list::sort::tests::torrent};

    #[test]
    fn active_counts_downloads_and_seeds() {
        let a = torrent("a", Kind::Air, StateName::Seeding);
        let i = torrent("i", Kind::Intake, StateName::Paused);
        let d = torrent("d", Kind::Intake, StateName::Downloading);
        assert_eq!(active(&[a, i, d]), 2);
    }

    #[test]
    fn a_longer_refresh_skips_snapshots() {
        let t0 = Instant::now();
        let mut last = None;
        let at = |ms: u64| t0 + Duration::from_millis(ms);
        // The default takes every one.
        assert!(take_snapshot(&mut last, 500, at(0)));
        assert!(take_snapshot(&mut last, 500, at(495)));
        // Two seconds: one in four.
        let mut last = None;
        let taken: Vec<u64> = (0..9)
            .map(|i| i * 500)
            .filter(|&ms| take_snapshot(&mut last, 2000, at(ms)))
            .collect();
        assert_eq!(taken, [0, 2000, 4000]);
    }
}
