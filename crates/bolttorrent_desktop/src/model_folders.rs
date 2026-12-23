//! «Недавние папки»: where downloads were last sent to by hand, for the folder menu of the add
//! dialog (`views::dialogs::gate::folder`). Kept in window.json while «Запоминать папку» is on.


use gpui_kit::Context;

use crate::{
    i18n::L,
    model::{AppModel, ToastAction, ToastTone},
};

/// No more than this many are kept.
pub const RECENT: usize = 10;

/// Two ways to write one folder: the case of the letters and a separator at the end say nothing
/// where the disk does not mind them.
pub fn same_folder(a: &str, b: &str) -> bool {
    let plain = |s: &str| {
        let s = s.trim();
        let s = if cfg!(windows) { s.replace('/', "\\") } else { s.to_owned() };
        let cut = s.trim_end_matches(std::path::MAIN_SEPARATOR);
        // The root of a disk keeps its own: "E:" is another place than "E:\".
        let s = if cut.is_empty() || cut.ends_with(':') { &s } else { cut };
        if cfg!(any(windows, target_os = "macos")) { s.to_lowercase() } else { s.to_owned() }
    };
    plain(a) == plain(b)
}

/// `folder` comes first; it stands in the list once.
pub fn with_folder(list: &[String], folder: &str) -> Vec<String> {
    let others = list.iter().filter(|f| !same_folder(f, folder)).cloned();
    std::iter::once(folder.to_owned()).chain(others).take(RECENT).collect()
}

impl AppModel {
    /// Something was put into `folder`, chosen by hand.
    pub fn note_folder(&mut self, folder: &str, cx: &mut Context<Self>) {
        if self.prefs.remembers_download_folder() && !folder.trim().is_empty() {
            self.set_recent_folders(with_folder(&self.prefs.recent_folders, folder), cx);
        }
    }

    pub fn set_recent_folders(&mut self, list: Vec<String>, cx: &mut Context<Self>) {
        if self.prefs.recent_folders == list {
            return;
        }
        self.keep(|path| crate::prefs::save_recent_folders(path, &list), cx);
        self.prefs.recent_folders = list;
        cx.notify();
    }

    /// Which way «Создать .torrent» opens the next time.
    pub fn set_create_for_tracker(&mut self, on: bool, cx: &mut Context<Self>) {
        self.keep(|path| crate::prefs::save_create_way(path, on), cx);
        self.prefs.create_for_tracker = Some(on);
    }

    /// «Очистить недавние», with the way back in the toast.
    pub fn clear_recent_folders(&mut self, cx: &mut Context<Self>) {
        let before = self.prefs.recent_folders.clone();
        self.set_recent_folders(Vec::new(), cx);
        let undo = ToastAction::new(L("Undo", "Вернуть"), move |m, cx| {
            m.set_recent_folders(before.clone(), cx);
        });
        let text = L("Recent folders cleared", "Недавние папки очищены");
        self.toast(text, ToastTone::Info, None, Some(undo), cx);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_folder_stands_once_and_the_last_comes_first() {
        let all: Vec<String> = (0..12).map(|n| format!("D:\\{n}")).collect();
        let list = all.iter().fold(Vec::new(), |list, f| with_folder(&list, f));
        assert_eq!(list.len(), RECENT);
        assert_eq!((list[0].as_str(), list[9].as_str()), ("D:\\11", "D:\\2"));
        let again = with_folder(&list, "D:\\5");
        assert_eq!((again.len(), again[0].as_str()), (RECENT, "D:\\5"));
        assert!(!same_folder("D:\\Films", "D:\\Films 2"));
    }

    #[cfg(windows)]
    #[test]
    fn one_folder_written_in_two_ways() {
        assert!(same_folder("E:\\Video\\", "e:/video"));
        assert!(same_folder("E:\\", "e:/") && !same_folder("E:\\", "E:"));
        let list = with_folder(&["e:\\video".to_owned()], "E:\\Video\\");
        assert_eq!(list, ["E:\\Video\\"]);
    }
}
