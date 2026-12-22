//! The window's part of updating BoltTorrent (`bolttorrent_services::update` does the work): what the
//! services tell about new versions, the toasts that say it, the buttons, and installing a
//! downloaded version when nobody is looking.

use std::{
    rc::Rc,
    time::Duration,
};
use web_time::Instant;

use gpui_kit::{AsyncApp, Context, WeakEntity};

use crate::{
    api::{UpdateFault, UpdateMode, UpdatePhase, UpdateView},
    i18n::{L, Lang, lang},
    model::{AppModel, SettingsSection, ToastAction, ToastTone},
    views::settings::updates::{NOTES_ROW, UPDATE_ROW, fault_words},
};

/// The window must have been out of sight this long before BoltTorrent restarts by itself.
const UNSEEN: Duration = Duration::from_secs(10 * 60);
/// Less than this coming in is no download worth waiting for, bytes a second.
const TRICKLE: u64 = 10 * 1024;

/// What the window remembers about updates besides the services' view.
#[derive(Default)]
pub struct UpdateWatch {
    /// The version and phase a toast has told of in this run.
    said: Option<(String, UpdatePhase)>,
    /// Since when the window is out of sight.
    hidden: Option<Instant>,
}

impl AppModel {
    /// The services' news about a version; what the user should know becomes a toast.
    pub(crate) fn take_update(&mut self, v: UpdateView, cx: &mut Context<Self>) {
        let old = std::mem::replace(&mut self.update, v.clone());
        if let Some(tray) = cx.try_global::<crate::tray::Tray>() {
            let ready = v.phase == UpdatePhase::Ready;
            tray.set_update(v.found.as_ref().filter(|_| ready).map(|f| f.version.clone()));
        }
        if v.updated_from.is_some() && old.updated_from.is_none() {
            let text = match lang() {
                Lang::En => format!("BoltTorrent is updated to {}", v.current),
                Lang::Ru => format!("BoltTorrent обновлён до {}", v.current),
            };
            let notes = v.news.is_some().then(|| ToastAction {
                label: L("What's new", "Что нового").to_owned(),
                run: Rc::new(|m: &mut AppModel, cx: &mut Context<AppModel>| {
                    m.show_updates(NOTES_ROW, cx)
                }),
            });
            self.toast(text, ToastTone::Ok, Some(15), notes, cx);
        }
        if let Some(f @ UpdateFault::Install(_)) = &v.fault
            && old.fault.as_ref() != Some(f)
        {
            let text = fault_words(f);
            self.toast(text, ToastTone::Error, None, Some(open_updates()), cx);
        }
        let Some(version) = v.found.as_ref().map(|f| f.version.clone()) else {
            return;
        };
        let asks = !v.installed || self.update_mode() != UpdateMode::Auto;
        let tell = match v.phase {
            UpdatePhase::Found => asks && v.fault.is_none(),
            // A version that failed has said so already.
            UpdatePhase::Ready => !matches!(v.fault, Some(UpdateFault::Install(_))),
            _ => false,
        };
        let what = (version.clone(), v.phase.clone());
        if !tell || self.update_watch.said.as_ref() == Some(&what) {
            return;
        }
        self.update_watch.said = Some(what);
        // Settings is open: its row says it.
        if self.settings_open {
            return;
        }
        let (text, action) = match (&v.phase, lang()) {
            (UpdatePhase::Ready, l) => (
                match l {
                    Lang::En => format!("BoltTorrent {version} is downloaded"),
                    Lang::Ru => format!("Скачана новая версия: {version}"),
                },
                ToastAction {
                    label: L("Restart and update", "Обновить").to_owned(),
                    run: Rc::new(|m: &mut AppModel, cx: &mut Context<AppModel>| {
                        m.install_update(cx)
                    }),
                },
            ),
            (_, Lang::En) => (format!("BoltTorrent {version} is out"), open_updates()),
            (_, Lang::Ru) => (format!("Вышла новая версия: {version}"), open_updates()),
        };
        self.toast(text, ToastTone::Info, Some(20), Some(action), cx);
    }

    pub fn update_mode(&self) -> UpdateMode {
        self.app
            .as_ref()
            .map_or(UpdateMode::default(), |a| a.behaviour.updates)
    }

    /// Settings → General, brought to a row of «Обновления».
    pub fn show_updates(&mut self, row: &str, cx: &mut Context<Self>) {
        self.settings_start = Some(format!("jump:{row}"));
        self.open_settings(true, Some(SettingsSection::General), cx);
    }

    /// «Проверить обновления» of the menus and the palette: the answer shows in Settings.
    pub fn look_for_updates(&mut self, cx: &mut Context<Self>) {
        self.show_updates(UPDATE_ROW, cx);
        if matches!(
            self.update.phase,
            UpdatePhase::Idle | UpdatePhase::Fresh | UpdatePhase::Found
        ) {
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
        let task = self.act(
            L("Couldn't start the update", "Не удалось начать обновление"),
            call,
            cx,
        );
        let demo = self.is_demo();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            if task.await.is_some() && !demo {
                let _ = this.update(cx, |_, cx| cx.quit());
            }
        })
        .detach();
    }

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

    /// Whether the window, out of sight for `unseen`, may restart to update: nothing comes in,
    /// nothing is being checked, moved or watched, and no dialog is left half filled.
    pub(crate) fn may_update_alone(&self, unseen: Duration) -> bool {
        let v = &self.update;
        let waits = v.phase == UpdatePhase::Ready
            && v.installed
            && v.alone
            && self.update_mode() == UpdateMode::Auto;
        let filling = self.gate.is_some()
            || self.create_open
            || self.editing.is_some()
            || self.links.is_some()
            || self.add_peers_for.is_some()
            || self.replacing_trackers.is_some()
            || self.settings_file.is_some()
            || self.removing.is_some()
            || self.rss_open
            || self.picking_look
            || self.win.confirm.is_some();
        waits
            && unseen >= UNSEEN
            && !filling
            && !self.backend().busy()
            && self.snap.as_deref().is_some_and(|s| {
                s.down_bps < TRICKLE
                    && !s.torrents.iter().any(|t| t.state.on_files())
            })
    }
}

/// «Показать»: the row in Settings, where the rest is done.
fn open_updates() -> ToastAction {
    ToastAction {
        label: L("Show", "Показать").to_owned(),
        run: Rc::new(|m: &mut AppModel, cx: &mut Context<AppModel>| {
            m.show_updates(UPDATE_ROW, cx)
        }),
    }
}
