//! The window's part of updating BoltTorrent (`bolttorrent_services::update` does the work): what the
//! services tell of new versions, the window of their news, the buttons, and installing a
//! downloaded version when nobody is looking.
//!
//! A newer version is said once, by the pill in the title bar (`views::update`), which stays there: no
//! note comes and goes for it. A note comes for what the person has to hear: that BoltTorrent was
//! updated, that it could not be, and the answer to «Проверить обновления».

use std::{
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::{AsyncApp, Context, WeakEntity};

use crate::{
    api::{UpdateFault, UpdateMode, UpdatePhase, UpdateView},
    i18n::{L, Lf},
    model::{AppModel, SettingsSection, ToastAction, ToastTone},
    views::{
        session_ctl::Confirm,
        settings::updates::fault_words,
        update::{
            news::NewsOf,
            say::{Say, Trouble, say},
        },
    },
};

/// The window must have been out of sight this long before BoltTorrent restarts by itself.
const UNSEEN: Duration = Duration::from_secs(10 * 60);
/// Less than this coming in is no download worth waiting for, bytes a second.
const TRICKLE: u64 = 10 * 1024;
/// The note that answers «Проверить обновления», and the one of an installation that failed.
const CHECK: &str = "update-check";
const FAILED: &str = "update-failed";
/// The note that BoltTorrent was updated.
const UPDATED: &str = "updated";

/// What the window remembers about updates besides the services' view.
#[derive(Default)]
pub struct UpdateWatch {
    /// How things stood before the look that is going on.
    phase: UpdatePhase,
    /// The person asked whether there is a newer version and has no answer yet.
    asked: bool,
    /// Since when the window is out of sight.
    hidden: Option<Instant>,
}

impl AppModel {
    /// What there is to say of a newer version now (`views::update::say`).
    pub fn update_say(&self) -> Say {
        let v = &self.update;
        let phase = match &v.phase {
            UpdatePhase::Checking if v.found.is_some() => &self.update_watch.phase,
            now => now,
        };
        say(v, phase, self.update_mode())
    }

    /// The services' news about a version.
    pub(crate) fn take_update(&mut self, v: UpdateView, cx: &mut Context<Self>) {
        let old = std::mem::replace(&mut self.update, v.clone());
        if v.phase != UpdatePhase::Checking {
            self.update_watch.phase = v.phase.clone();
        }
        if let Some(tray) = cx.try_global::<crate::tray::Tray>() {
            tray.set_update(match self.update_say() {
                Say::Ready(version) => Some(version),
                _ => None,
            });
        }
        // Installed (the demo goes on without a restart), or taken back: nothing to show there.
        if v.found.is_none() && self.news == Some(NewsOf::Update) {
            self.news = None;
        }
        if v.updated_from.is_some() && old.updated_from.is_none() {
            let text = Lf!(
                "BoltTorrent is updated to {current}",
                "BoltTorrent обновлён до {current}",
                current = v.current,
            );
            let news = self.whats_new_action();
            self.toast_instead(UPDATED, text, ToastTone::Ok, Some(15), news, cx);
        }
        if let Some(f @ (UpdateFault::Install(_) | UpdateFault::NotAllowed)) = &v.fault
            && old.fault.as_ref() != Some(f)
        {
            let text = fault_words(f);
            let more = ToastAction::new(L("What to do", "Что делать"), |m, cx| m.open_news(cx));
            self.toast_instead(FAILED, text, ToastTone::Error, None, Some(more), cx);
        }
        if self.update_watch.asked && v.phase != UpdatePhase::Checking {
            self.answer_check(&v, cx);
        }
    }

    /// What «Проверить обновления» found: the news, where nothing else is open, or a note.
    fn answer_check(&mut self, v: &UpdateView, cx: &mut Context<Self>) {
        self.update_watch.asked = false;
        self.dismiss_topic(CHECK, cx);
        if let Some(fault) = &v.fault {
            let again = ToastAction::new(L("Try again", "Повторить"), |m, cx| {
                m.look_for_updates(cx)
            });
            let text = fault_words(fault);
            self.toast_instead(CHECK, text, ToastTone::Error, Some(12), Some(again), cx);
        } else if v.found.is_some() {
            // It was asked for; but what was opened meanwhile is not covered, the pill is there.
            if !self.modal_open() {
                self.open_news(cx);
            }
        } else {
            let text = Lf!(
                "You have the latest version, {current}",
                "У вас последняя версия, {current}",
                current = v.current,
            );
            let news = self.whats_new_action();
            self.toast_instead(CHECK, text, ToastTone::Ok, Some(8), news, cx);
        }
    }

    pub fn update_mode(&self) -> UpdateMode {
        self.app
            .as_ref()
            .map_or(UpdateMode::default(), |a| a.behaviour.updates)
    }

    // ---- the news ----------------------------------------------------------------------------

    /// What a press on the pill does: the news of the newer version with the button that puts it
    /// in. From the disk image there is something to do first.
    pub fn open_news(&mut self, cx: &mut Context<Self>) {
        match self.update_say() {
            Say::Nothing => self.news = Some(NewsOf::Current),
            Say::Trouble(Trouble::Image { can_move }, _) => self.ask_move(can_move),
            _ => self.show_news(cx),
        }
        cx.notify();
    }

    /// The news of the newer version, whatever stands in its way.
    pub fn show_news(&mut self, cx: &mut Context<Self>) {
        // It says at its foot what the note said.
        self.dismiss_topic(FAILED, cx);
        self.news = Some(NewsOf::Update);
        cx.notify();
    }

    /// «Что нового»: what the version that runs brought.
    pub fn open_whats_new(&mut self, cx: &mut Context<Self>) {
        // The note that leads here has done its work.
        self.dismiss_topic(UPDATED, cx);
        self.news = Some(NewsOf::Current);
        cx.notify();
    }

    pub fn close_news(&mut self, cx: &mut Context<Self>) {
        self.news = None;
        cx.notify();
    }

    /// The button of a note about the version that runs.
    pub fn whats_new_action(&self) -> Option<ToastAction> {
        Some(ToastAction::new(L("What's new", "Что нового"), |m, cx| m.open_whats_new(cx)))
    }

    /// Settings → General, brought to a row of «Обновления».
    pub fn show_updates(&mut self, row: &str, cx: &mut Context<Self>) {
        self.settings_start = Some(format!("jump:{row}"));
        self.open_settings(true, Some(SettingsSection::General), cx);
    }

    // ---- a Mac: from the disk image into Applications ----------------------------------------------

    /// The question before BoltTorrent moves itself into Applications, or how to do it by hand.
    fn ask_move(&mut self, can_move: bool) {
        let title = L(
            "BoltTorrent is not installed yet",
            "BoltTorrent ещё не\u{a0}установлен",
        );
        self.win.confirm = Some(if can_move {
            Confirm {
                title: title.to_owned(),
                about: None,
                text: L(
                    "It runs from the disk image and can't update itself there. It will move to Applications, open from there and eject the image. Your torrents and settings stay.",
                    "Он запущен с\u{a0}образа диска и\u{a0}обновляться там не\u{a0}может. BoltTorrent переместит себя в\u{a0}«Программы», откроется оттуда и\u{a0}извлечёт образ. Раздачи и\u{a0}настройки останутся.",
                )
                .to_owned(),
                ok: L("Move to Applications", "Переместить в\u{a0}«Программы»").to_owned(),
                danger: false,
                run: Rc::new(|m: &mut AppModel, cx: &mut Context<AppModel>| m.move_to_applications(cx)),
                other: None,
            }
        } else {
            Confirm {
                title: title.to_owned(),
                about: None,
                text: L(
                    "It runs from the disk image and can't update itself there. Quit it, drag it to Applications in the image's window and open it from there.",
                    "Он запущен с\u{a0}образа диска и\u{a0}обновляться там не\u{a0}может. Завершите его, перетащите в\u{a0}«Программы» в\u{a0}окне образа и\u{a0}откройте оттуда.",
                )
                .to_owned(),
                ok: L("Quit BoltTorrent", "Завершить BoltTorrent").to_owned(),
                danger: false,
                run: Rc::new(crate::views::session_ctl::leave),
                other: None,
            }
        });
    }

    /// BoltTorrent copies itself into Applications and opens from there once this one has quit.
    pub fn move_to_applications(&mut self, cx: &mut Context<Self>) {
        let call = self.backend().move_to_applications();
        let what = L(
            "Couldn't move BoltTorrent",
            "Не удалось переместить BoltTorrent",
        );
        self.then_quit(what, call, cx);
    }

    // ---- looking, downloading, installing -----------------------------------------------------------

    /// «Проверить обновления» of the menus and the palette: the news when there is a newer
    /// version, else a look and its answer where the person is.
    pub fn look_for_updates(&mut self, cx: &mut Context<Self>) {
        if self.update_say() != Say::Nothing {
            return self.open_news(cx);
        }
        self.update_watch.asked = true;
        self.dismiss_topic(CHECK, cx);
        let text = L("Looking for a newer version…", "Ищем новую версию…");
        self.toast_instead(CHECK, text, ToastTone::Info, Some(60), None, cx);
        if self.update.phase != UpdatePhase::Checking {
            self.check_update(cx);
        }
    }

    pub fn check_update(&mut self, cx: &mut Context<Self>) {
        let call = self.backend().check_update();
        self.act(
            L("Couldn't check for updates", "Не удалось проверить обновления"),
            call,
            cx,
        )
        .detach();
    }

    pub fn download_update(&mut self, cx: &mut Context<Self>) {
        let call = self.backend().download_update();
        self.act(
            L("Couldn't download the update", "Не удалось скачать обновление"),
            call,
            cx,
        )
        .detach();
    }

    pub fn cancel_update(&mut self, cx: &mut Context<Self>) {
        let call = self.backend().cancel_update();
        self.act(L("Couldn't cancel", "Не удалось отменить"), call, cx)
            .detach();
    }

    /// Starts the installer of the downloaded version and quits; it starts BoltTorrent again, in
    /// the tray if that is where it was.
    pub fn install_update(&mut self, cx: &mut Context<Self>) {
        if self.update.phase != UpdatePhase::Ready {
            return;
        }
        let call = self.backend().install_update(!self.shown);
        let what = L("Couldn't start the update", "Не удалось начать обновление");
        self.then_quit(what, call, cx);
    }

    /// What the next start would not know: the tab of the network, the torrent and the window's place
    /// are kept anyway.
    fn keep_for_the_next(&self) {
        if let Some(path) = self.prefs_path()
            && self.stats_open
            && let Err(e) = crate::prefs::save_reopen_stats(&path, true)
        {
            tracing::warn!("Could not keep the open tab: {e:#}");
        }
    }

    /// The first start after an update goes on where the last one stopped.
    pub(crate) fn reopen_after_update(&mut self, cx: &mut Context<Self>) {
        if !std::mem::take(&mut self.prefs.reopen_stats) {
            return;
        }
        if let Some(path) = self.prefs_path()
            && let Err(e) = crate::prefs::save_reopen_stats(&path, false)
        {
            tracing::warn!("Could not note that the tab is open again: {e:#}");
        }
        self.open_stats(cx);
    }

    /// «Обновить» of the tray. Over something half done the window comes up with the news instead:
    /// a restart would lose it.
    pub fn update_from_the_tray(&mut self, cx: &mut Context<Self>) -> bool {
        let at_once = if self.win.locked {
            self.win.held.is_empty()
        } else {
            !self.half_done()
        };
        if at_once {
            self.install_update(cx);
        } else if !self.win.locked {
            self.open_news(cx);
        }
        at_once
    }

    /// `call` hands BoltTorrent over to its next copy: after an Ok this one quits.
    fn then_quit(
        &mut self,
        what: &'static str,
        call: crate::api::Call<()>,
        cx: &mut Context<Self>,
    ) {
        let task = self.act(what, call, cx);
        let demo = self.is_demo();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if task.await.is_some() && !demo {
                let _ = this.update(cx, |m, cx| {
                    m.keep_for_the_next();
                    cx.quit();
                });
            }
        })
        .detach();
    }

    // ---- by itself ---------------------------------------------------------------------------

    /// Every snapshot: a downloaded version is installed while nobody is looking.
    pub(crate) fn update_alone(&mut self, cx: &mut Context<Self>) {
        // A locked window keeps what came meanwhile until the password (`Held`): a restart would
        // lose it.
        let unseen = !self.shown
            && !self.prefs.mini.open
            && !self.win.panels_up
            && !self.win.locked;
        if !unseen {
            self.update_watch.hidden = None;
            return;
        }
        let since = *self.update_watch.hidden.get_or_insert_with(Instant::now);
        if self.may_update_alone(since.elapsed()) {
            self.update_watch.hidden = None;
            self.install_update(cx);
        }
    }

    /// Something a restart would lose: any window open over the list (a torrent being added, a page
    /// of Settings, what a search found, a question), things that wait for the password, words
    /// typed into the filter.
    fn half_done(&self) -> bool {
        self.gate.is_some() || self.modal_open() || !self.win.held.is_empty() || !self.search.is_empty()
    }

    /// Whether the window, out of sight for `unseen`, may restart to update: nothing comes in,
    /// nothing is being checked, moved or watched, and nothing is left half done.
    pub(crate) fn may_update_alone(&self, unseen: Duration) -> bool {
        let v = &self.update;
        let waits = v.phase == UpdatePhase::Ready
            && v.installed()
            && v.alone
            && self.update_mode() == UpdateMode::Auto;
        waits
            && unseen >= UNSEEN
            && !self.half_done()
            && !self.backend().busy()
            && self.snap.as_deref().is_some_and(|s| {
                s.down_bps < TRICKLE
                    && !s.torrents.iter().any(|t| t.state.on_files())
            })
    }
}
