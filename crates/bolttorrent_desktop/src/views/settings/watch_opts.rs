//! The options of each watched folder (qBittorrent's "Watched folder options"): where its
//! torrents download, their category, their content layout and whether they start paused; and
//! what happens to the .torrent file afterwards ("Delete .torrent files afterwards").

use crate::theme::{KeyStop as _, Words as _};
use std::rc::Rc;

use gpui_kit::{
    Context, Div, InteractiveElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use super::{SettingsView, defaults, ui};
use crate::{
    api::{ContentLayout, EngineSettings, TorrentFileAfter, WatchFolder},
    i18n::L,
    theme::Palette,
    views::dialogs::{leaf, select},
};

/// Menu ids of the selects of the first watched folders (a menu id is a `&'static str`).
const CAT_IDS: [&str; 12] = [
    "set-wf-cat-0",
    "set-wf-cat-1",
    "set-wf-cat-2",
    "set-wf-cat-3",
    "set-wf-cat-4",
    "set-wf-cat-5",
    "set-wf-cat-6",
    "set-wf-cat-7",
    "set-wf-cat-8",
    "set-wf-cat-9",
    "set-wf-cat-10",
    "set-wf-cat-11",
];
const LAYOUT_IDS: [&str; 12] = [
    "set-wf-lay-0",
    "set-wf-lay-1",
    "set-wf-lay-2",
    "set-wf-lay-3",
    "set-wf-lay-4",
    "set-wf-lay-5",
    "set-wf-lay-6",
    "set-wf-lay-7",
    "set-wf-lay-8",
    "set-wf-lay-9",
    "set-wf-lay-10",
    "set-wf-lay-11",
];

const LAYOUTS: [Option<ContentLayout>; 4] = [
    None,
    Some(ContentLayout::Original),
    Some(ContentLayout::Subfolder),
    Some(ContentLayout::NoSubfolder),
];

fn layout_label(l: Option<ContentLayout>) -> &'static str {
    match l {
        None => L("Layout as set", "Раскладка как в настройках"),
        Some(ContentLayout::Original) => L("Original", "Как в\u{a0}торренте"),
        Some(ContentLayout::Subfolder) => L("Create subfolder", "Создать подпапку"),
        Some(ContentLayout::NoSubfolder) => L("No subfolder", "Без подпапки"),
    }
}

impl SettingsView {
    /// Changes the options of one watched folder; a folder left with no options of its own is
    /// dropped from the list.
    fn edit_watch(
        &mut self,
        dir: String,
        cx: &mut Context<Self>,
        edit: impl FnOnce(&mut WatchFolder),
    ) {
        self.save_adding(cx, move |a| {
            let path = std::path::PathBuf::from(&dir);
            let pos = match a
                .watch
                .iter()
                .position(|w| bolttorrent_core::adding::same_folder(&w.folder, &path))
            {
                Some(i) => i,
                None => {
                    a.watch.push(WatchFolder {
                        folder: path,
                        ..WatchFolder::default()
                    });
                    a.watch.len() - 1
                }
            };
            edit(&mut a.watch[pos]);
            let w = &a.watch[pos];
            if w.save_path.is_none()
                && w.category.is_none()
                && w.start_paused.is_none()
                && w.layout.is_none()
            {
                a.watch.remove(pos);
            }
        });
    }

    /// The line of options under watched folder `i`.
    pub(super) fn watch_options(
        &mut self,
        i: usize,
        dir: &str,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let w = s
            .adding
            .watch_folder(std::path::Path::new(dir))
            .cloned()
            .unwrap_or_default();
        let mut line = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .text_size(crate::theme::fs(12.5));
        // Where its torrents download.
        let folder_label = match &w.save_path {
            Some(f) => leaf(&f.display().to_string()).to_owned(),
            None => L("Download folder", "Папка загрузок").to_owned(),
        };
        let d = dir.to_owned();
        line = line.child(
            ui::button(
                SharedString::from(format!("set-wf-dir-{i}")),
                Some("folder"),
                folder_label,
                p,
            )
            .max_w(px(200.))
            .overflow_hidden()
            .tooltip(crate::views::dialogs::tip(
                w.save_path
                    .as_ref()
                    .map(|f| f.display().to_string())
                    .unwrap_or_else(|| {
                        L(
                            "Its torrents download to the download folder (or their category's)",
                            "Его раздачи качаются в папку загрузок (или в папку категории)",
                        )
                        .to_owned()
                    }),
            ))
            .on_click(cx.listener(move |this, _, _, cx| {
                let d = d.clone();
                this.pick_path(true, cx, move |this, f, cx| {
                    this.edit_watch(d, cx, |w| w.save_path = Some(f.into()))
                });
            })),
        );
        if w.save_path.is_some() {
            let d = dir.to_owned();
            line = line.child(
                ui::x_btn(
                    SharedString::from(format!("set-wf-dir-off-{i}")),
                    "x",
                    L("Use the download folder", "В папку загрузок"),
                    p,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_watch(d.clone(), cx, |w| w.save_path = None)
                })),
            );
        }
        if let (Some(cat_id), Some(lay_id)) = (CAT_IDS.get(i), LAYOUT_IDS.get(i)) {
            if !s.categories.is_empty() {
                let mut choices = vec![L("No category", "Без категории").to_owned()];
                choices.extend(s.categories.iter().map(|c| c.name.clone()));
                let chosen = w
                    .category
                    .as_ref()
                    .and_then(|c| s.categories.iter().position(|x| &x.name == c))
                    .map_or(0, |i| i + 1);
                let names: Vec<String> = s.categories.iter().map(|c| c.name.clone()).collect();
                let d = dir.to_owned();
                line = line.child(select(
                    cat_id,
                    &choices,
                    chosen,
                    28.,
                    p,
                    window,
                    cx,
                    |this: &mut Self| &mut this.menus,
                    Rc::new(move |this: &mut Self, k, _, cx| {
                        let cat = k.checked_sub(1).and_then(|k| names.get(k).cloned());
                        this.edit_watch(d.clone(), cx, move |w| w.category = cat);
                    }),
                    self.menus.open == Some(*cat_id),
                ));
            }
            let choices: Vec<String> = LAYOUTS
                .iter()
                .map(|l| layout_label(*l).to_owned())
                .collect();
            let chosen = LAYOUTS.iter().position(|l| *l == w.layout).unwrap_or(0);
            let d = dir.to_owned();
            line = line.child(select(
                lay_id,
                &choices,
                chosen,
                28.,
                p,
                window,
                cx,
                |this: &mut Self| &mut this.menus,
                Rc::new(move |this: &mut Self, k, _, cx| {
                    let layout = LAYOUTS.get(k).copied().flatten();
                    this.edit_watch(d.clone(), cx, move |w| w.layout = layout);
                }),
                self.menus.open == Some(*lay_id),
            ));
        }
        let paused = w.start_paused.unwrap_or(s.adding.start_paused);
        let d = dir.to_owned();
        let (hover, press) = (p.raise_2, p.raise_3);
        line.child(
            div()
                .id(SharedString::from(format!("set-wf-paused-{i}")))
                .h(px(30.))
                .px(px(8.))
                .rounded(crate::theme::r(7.))
                .row(8.)
                .cursor_pointer()
                .key_stop()
                .text_color(p.text_2)
                .hover(move |s| s.bg(hover))
                .active(move |s| s.bg(press))
                .child(ui::check_square(paused, p))
                .child(L("Start paused", "На паузе"))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_watch(d.clone(), cx, move |w| w.start_paused = Some(!paused))
                })),
        )
    }

    /// «Файл .torrent после добавления» (qBittorrent's "Delete .torrent files afterwards"): a
    /// dependent row of the watched folders, the choice under its text.
    pub(super) fn watch_after(
        &mut self,
        s: &EngineSettings,
        parent_on: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let now = s.adding.watch_after;
        let default = defaults::engine().adding.watch_after;
        let control = ui::choice(
            "set-wf-after",
            &[
                (
                    TorrentFileAfter::Never,
                    L("Rename to .added", "Переименовать в .added"),
                ),
                (
                    TorrentFileAfter::IfAdded,
                    L("Delete if added", "Удалить, если добавлен"),
                ),
                (
                    TorrentFileAfter::Always,
                    L("Always delete", "Удалять всегда"),
                ),
            ],
            now,
            p,
            |v| {
                Box::new(cx.listener(move |this, _, _, cx| {
                    this.save_adding(cx, move |a| a.watch_after = v)
                }))
            },
        );
        ui::Row::new(
            "set-wf-after-row",
            L("The .torrent file afterwards", "Файл .torrent после добавления"),
        )
        .hint(L(
            "Renamed, it is taken only once. A file that could not be added becomes .error unless it is always deleted.",
            "Переименованный берётся только раз. Файл, который не добавился, станет .error, если не выбрано «удалять всегда»",
        ))
        .control(control)
        .sub(parent_on)
        .changed(
            now != default,
            cx.listener(move |this, _, _, cx| {
                this.save_adding(cx, move |a| a.watch_after = default)
            }),
        )
    }
}
