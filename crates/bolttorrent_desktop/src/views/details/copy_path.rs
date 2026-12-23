//! "Copy path" of the Files tab (qBittorrent's Content → Copy path): the full path of a file or
//! folder on disk, from the torrent's folder and the file's path in the torrent.

use std::path::PathBuf;

use gpui_kit::{
    AnyElement, ClipboardItem, Context, IntoElement, SharedString, StatefulInteractiveElement as _,
    Styled as _,
};

use super::{DetailsView, ui};
use crate::{
    i18n::{L, Lf},
    model::ToastTone,
    theme::{Palette, glyph},
};

/// Where `path` (its parts in the torrent) lies under the torrent's `folder`.
pub fn disk_path(folder: &str, path: &[String]) -> PathBuf {
    let mut out = PathBuf::from(folder);
    out.extend(path);
    out
}

impl DetailsView {
    pub(super) fn copy_path_button(
        &self,
        id: impl Into<SharedString>,
        full: PathBuf,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let name = full
            .file_name()
            .map(|n| n.to_string_lossy().into_owned())
            .unwrap_or_default();
        let tip = Lf!("Copy the path of “{name}”", "Скопировать путь к «{name}»");
        let model = self.model.clone();
        ui::icon_button(id, glyph::COPY, true, &tip, p)
            .flex_shrink_0()
            .text_color(p.text_3)
            .on_click(cx.listener(move |_, _, _, cx| {
                // Not the tick of the row it sits in.
                cx.stop_propagation();
                cx.write_to_clipboard(ClipboardItem::new_string(full.display().to_string()));
                model.update(cx, |m, cx| {
                    m.say(L("Path copied", "Путь скопирован"), ToastTone::Ok, cx)
                });
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_files_path_is_its_parts_under_the_torrents_folder() {
        let p = disk_path("Downloads", &["Season 1".into(), "e01.mkv".into()]);
        assert_eq!(p, ["Downloads", "Season 1", "e01.mkv"].iter().collect::<PathBuf>());
    }
}
