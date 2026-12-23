//! What the disk says of the folders and programs the pages name: a drive that was unplugged, a
//! program that is gone. Asked away from the window's thread, once for each and again after a
//! while; until the answer comes nothing is wrong.

use std::{
    collections::HashMap,
    time::{Duration, Instant},
};

use gpui_kit::{AsyncApp, Context, WeakEntity};

use super::SettingsView;
use crate::i18n::{L, Lf};

/// How long an answer stands.
const FRESH: Duration = Duration::from_secs(10);

#[derive(Default)]
pub(super) struct Places {
    /// By the folder or the command line: it is there, and when it was asked.
    known: HashMap<String, (bool, Instant)>,
}

/// The drive of a folder as people call it: «E:», `\\\\nas\\films`, the volume of a Mac, on Linux
/// where it is mounted.
fn drive_name(folder: &str) -> String {
    #[cfg(target_os = "linux")]
    if folder.starts_with('/') && !folder.starts_with("/Volumes/") {
        return bolttorrent_core::disk::volume_root(folder.as_ref()).display().to_string();
    }
    drive_in_path(folder).to_owned()
}

fn drive_in_path(folder: &str) -> &str {
    if folder.as_bytes().get(1) == Some(&b':') {
        return &folder[..2];
    }
    // A share is its server and its first folder; a volume "/Volumes/Stick".
    let start = if folder.starts_with("\\\\") { 2 } else { 1 };
    let mut ends = folder.char_indices().skip(start).filter(|(_, c)| matches!(c, '\\' | '/'));
    ends.nth(1).map_or(folder, |(i, _)| &folder[..i])
}

impl SettingsView {
    /// Whether `what` is there as last heard; asked again when that was a while ago.
    fn is_there(
        &mut self,
        what: &str,
        ask: impl FnOnce(&dyn crate::api::Backend) -> crate::api::Call<bool>,
        cx: &mut Context<Self>,
    ) -> bool {
        let known = self.places.known.get(what).copied();
        if known.is_none_or(|(_, at)| at.elapsed() > FRESH) {
            let last = known.is_none_or(|(there, _)| there);
            self.places.known.insert(what.to_owned(), (last, Instant::now()));
            let call = ask(self.model.read(cx).backend().as_ref());
            let what = what.to_owned();
            cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                // An error says nothing of the place.
                let there = call.await.unwrap_or(true);
                let _ = this.update(cx, |this, cx| {
                    let was = this.places.known.insert(what, (there, Instant::now()));
                    if was.is_none_or(|(w, _)| w != there) {
                        cx.notify();
                    }
                });
            })
            .detach();
        }
        known.is_none_or(|(there, _)| there)
    }

    /// What to say of a folder whose drive is not there now. A folder that is only missing is
    /// made when the first file comes.
    pub(super) fn drive_away(&mut self, folder: &str, cx: &mut Context<Self>) -> Option<String> {
        let asked = folder.to_owned();
        let there = self.is_there(
            folder,
            move |b| {
                let free = b.free_space(&asked);
                Box::pin(async move { free.await.map(|f| f.is_some()) })
            },
            cx,
        );
        let drive = drive_name(folder);
        (!there).then(|| {
            Lf!(
                "{drive} isn't connected now. Connect it or choose another folder.",
                "Диск {drive} сейчас не подключён. Подключите его или выберите другую папку",
            )
        })
    }

    /// What to say of a command line whose program is gone.
    pub(super) fn program_gone(&mut self, command: &str, cx: &mut Context<Self>) -> Option<String> {
        let asked = command.to_owned();
        let there = self.is_there(command, move |b| b.program_there(&asked), cx);
        (!there).then(|| {
            L(
                "This program is not there any more. Choose it again.",
                "Этой программы на месте нет. Выберите её заново",
            ).to_owned()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::drive_name;

    #[test]
    fn a_drive_is_called_as_people_call_it() {
        assert_eq!(drive_name("E:\\Films\\New"), "E:");
        assert_eq!(drive_name("\\\\nas\\films\\new"), "\\\\nas\\films");
        assert_eq!(drive_name("\\\\nas\\films"), "\\\\nas\\films");
        assert_eq!(drive_name("/Volumes/Stick/Films"), "/Volumes/Stick");
        #[cfg(target_os = "linux")]
        assert_eq!(drive_name("/run/media/ann/Stick/Films/New"), "/run/media/ann/Stick");
        assert_eq!(drive_name("Ж"), "Ж");
        assert_eq!(drive_name(""), "");
    }
}
