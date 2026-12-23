//! Folders the model keeps an eye on: free space, the add dialog's last one, the parts folder, qBittorrent's
//! torrents.

use super::*;
use crate::views::after::After as _;

/// How long an answer about free space stands before it is asked again.
const FREE_EVERY: Duration = Duration::from_secs(30);

/// Settings → General's row that brings qBittorrent's torrents over (`AppModel::open_qb_import`).
pub const QB_ROW: &str = "set-qb-import";

impl AppModel {
    /// The tray's finished download: its folder in Explorer, as the notification's «Открыть
    /// папку» does.
    pub fn open_folder_of(&mut self, hash: &str, cx: &mut Context<Self>) {
        let Some(folder) = self.torrent(hash).map(|t| t.folder.clone()) else {
            return;
        };
        let call = self.backend.reveal(&folder);
        self.act(
            L("Couldn't open the folder", "Не удалось открыть папку"),
            call,
            cx,
        )
        .detach();
    }

    /// The toast of a lost adapter: Air waits for it, and «Выбрать адаптер» opens Settings →
    /// Network at the adapter's row.
    /// The folder for parts of files that are not chosen is not there: one note for all the
    /// torrents it touches, until it is back or another one is named.
    pub(super) fn tell_parts_gone(&mut self, s: &Snapshot, cx: &mut Context<Self>) {
        let was = self.snap.as_deref().and_then(|o| o.parts_gone.as_ref());
        if was == s.parts_gone.as_ref() {
            return;
        }
        match &s.parts_gone {
            Some(gone) => self.parts_note(gone, cx),
            None => self.dismiss_topic("parts", cx),
        }
    }

    pub(super) fn parts_note(&mut self, gone: &crate::api::PartsGone, cx: &mut Context<Self>) {
        let folder = gone.folder.display().to_string();
        let (torrents, pieces) = (u64::from(gone.torrents), u64::from(gone.pieces));
        let torrents = count(torrents, ["torrent", "torrents"], ["раздача", "раздачи", "раздач"]);
        let pieces = count(pieces, ["piece", "pieces"], ["кусок", "куска", "кусков"]);
        let text = Lf!(
            "The folder for parts of unchosen files is missing: {folder} ({torrents}, {pieces}). Your files are whole. Show where it is now, or choose an empty one to download the parts again.",
            "Нет папки для частей невыбранных файлов: {folder} ({torrents}, {pieces}). Ваши файлы целы. Покажите, где она теперь, или выберите пустую, и\u{a0}части скачаются заново.",
        );
        let pick = ToastAction::new(L("Choose the folder…", "Выбрать папку…"), |_, cx| {
            crate::views::dialogs::parts_folder_dialog(cx)
        });
        self.toast_instead("parts", text, ToastTone::Error, None, Some(pick), cx);
    }

    /// How many torrents of qBittorrent could come over, as last answered (0 until the first
    /// answer); asked again when the answer is half a minute old.
    pub fn qb_waiting(&mut self, cx: &mut Context<Self>) -> usize {
        if self.prefs.qb_declined {
            return 0;
        }
        let (known, fresh) = match self.qb_fresh {
            Some((n, at)) => (n, at.elapsed() < FREE_EVERY),
            None => (0, false),
        };
        if !fresh {
            self.qb_fresh = Some((known, std::time::Instant::now()));
            let call = self.backend.qb_look();
            cx.after_ok(call, move |m, look, cx| {
                if let Some((n, _)) = m.qb_fresh.as_mut()
                    && *n != look.fresh
                {
                    *n = look.fresh;
                    cx.notify();
                }
            });
        }
        known
    }

    /// × on the offer to move from qBittorrent: it does not come back by itself; the toast says
    /// where it is, and «Отменить» brings it back.
    pub fn decline_qb(&mut self, declined: bool, cx: &mut Context<Self>) {
        self.prefs.qb_declined = declined;
        self.keep_quietly("the window's settings", |path| crate::prefs::save_qb_declined(path, declined));
        if declined {
            let undo = ToastAction::undo(|m, cx| m.decline_qb(false, cx));
            let said = L(
                "You can bring the torrents over later: Settings → General → Moving and backup",
                "Раздачи можно перенести и\u{a0}позже: Настройки → Общие → Перенос и\u{a0}копия",
            );
            self.toast(said, ToastTone::Info, Some(8), Some(undo), cx);
        }
        cx.notify();
    }

    /// «Перенести…»: Settings → General, brought to the row that does it and lit.
    pub fn open_qb_import(&mut self, cx: &mut Context<Self>) {
        self.settings_start = Some(format!("jump:{QB_ROW}"));
        self.open_settings(true, Some(SettingsSection::General), cx);
    }

    /// The free space on `folder`'s disk as last answered (`None` until the first answer);
    /// asked again when the folder changes or the answer is half a minute old.
    pub fn free_space_of(&mut self, folder: &str, cx: &mut Context<Self>) -> Option<u64> {
        let (known, fresh) = match &self.free {
            Some((f, v, at)) if f == folder => (*v, at.elapsed() < FREE_EVERY),
            _ => (None, false),
        };
        if !fresh {
            self.free = Some((folder.to_owned(), known, std::time::Instant::now()));
            let call = self.backend.free_space(folder);
            let asked = folder.to_owned();
            cx.after_ok(call, move |m, v, cx| {
                if let Some((f, old, _)) = m.free.as_mut()
                    && *f == asked
                    && *old != v
                {
                    *old = v;
                    cx.notify();
                }
            });
        }
        known
    }

    /// The initial destination for interactive downloads only. The remembered folder is taken
    /// only while the last look found it there (`check_add_folder`).
    pub fn add_folder(&self, auto: bool) -> String {
        let default_dir = self.app.as_ref().map_or("", |a| a.download_dir.as_str());
        let there = |f: &str| {
            self.add_folder_there
                .as_ref()
                .is_some_and(|(seen, there)| seen == f && *there)
        };
        self.prefs.add_folder(default_dir, auto, there)
    }

    pub fn set_remember_download_folder(
        &mut self,
        enabled: bool,
        restore: Option<crate::prefs::LastDownload>,
        cx: &mut Context<Self>,
    ) -> bool {
        let path = if self.is_demo() {
            None
        } else {
            self.prefs_path.as_deref()
        };
        let saved = self
            .prefs
            .set_remember_download_folder(enabled, restore, path);
        let ok = saved.is_ok();
        self.prefs_saved(saved, cx);
        if ok {
            self.add_folder_there = None;
            self.check_add_folder(cx);
            cx.notify();
        }
        ok
    }

    /// Looks whether the remembered folder of the add dialogs is there, off the window's thread:
    /// a network drive that went away can keep `is_dir` waiting for seconds. The answer serves
    /// the next opening.
    pub fn check_add_folder(&mut self, cx: &mut Context<Self>) {
        let Some(folder) = self.prefs.last_download.as_ref().map(|l| l.folder.clone()) else {
            return;
        };
        let path = std::path::PathBuf::from(&folder);
        let look = cx
            .background_executor()
            .spawn(async move { path.is_dir() });
        cx.after(look, move |m, there, _| {
            // A folder check can finish after the user has forgotten or replaced it.
            if m.prefs
                .last_download
                .as_ref()
                .is_some_and(|last| last.folder == folder)
            {
                m.add_folder_there = Some((folder, there));
            }
        });
    }

    /// A folder chosen by hand in Add Torrent or Add Links, once something was added to it.
    pub fn remember_add_folder(&mut self, folder: &str, cx: &mut Context<Self>) {
        if !self.prefs.remembers_download_folder() {
            return;
        }
        let Some(app) = &self.app else { return };
        let last = crate::prefs::LastDownload {
            folder: folder.to_owned(),
            default_dir: app.download_dir.clone(),
        };
        self.keep(|path| last.save_to(path), cx);
        // A torrent was just added there: it is there.
        self.add_folder_there = Some((last.folder.clone(), true));
        self.prefs.last_download = Some(last);
        self.note_folder(folder, cx);
        cx.notify();
    }

    /// New downloads go to `folder` («Изменить» on the line over the empty Intake): saved as
    /// Settings saves it, with «Отменить» in the toast.
    pub fn set_download_dir(&mut self, folder: String, cx: &mut Context<Self>) {
        let Some(before) = self.app.as_ref().map(|a| a.download_dir.clone()) else {
            return;
        };
        if before == folder {
            return;
        }
        let what = L(
            "Couldn't save the settings",
            "Не удалось сохранить настройки",
        );
        self.save_app_settings(what, move |a| a.download_dir = folder, cx);
        let undo = ToastAction::undo(move |m, cx| {
            let back = before.clone();
            m.save_app_settings(what, move |a| a.download_dir = back, cx);
        });
        self.toast(
            L("Saved: Download folder", "Сохранено: Папка загрузок"),
            ToastTone::Info,
            Some(6),
            Some(undo),
            cx,
        );
    }
}
