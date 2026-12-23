//! The add dialog's part of qBittorrent's add options (Intake): content layout, stop
//! condition, automatic management, first in the queue, skipping the hash check, and the files
//! the excluded names of Settings → Downloads leave out.

use std::{collections::BTreeSet, rc::Rc};

use gpui_kit::{
    AnyElement, Context, Div, InteractiveElement as _, IntoElement, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Window, div, px, prelude::FluentBuilder as _,
};

use super::{GateView, ratio_choices, ratio_label};
use crate::{
    api::{AddOptions, AddingSettings, Category, ContentLayout, Preview, Source, StopCondition},
    i18n::L,
    theme::{self, Palette, glyph},
    views::dialogs::{Btn, Size, btn, check, select, tip},
};

/// What the dialog will ask for; starts from the settings for each new torrent.
#[derive(Clone, Debug, Default)]
pub struct Choice {
    pub layout: ContentLayout,
    pub stop: StopCondition,
    pub top: bool,
    pub skip_check: bool,
    pub auto_tmm: bool,
}

impl Choice {
    pub fn from_settings(a: &AddingSettings) -> Self {
        Self {
            layout: a.content_layout,
            stop: a.stop_condition,
            top: a.add_to_top,
            skip_check: false,
            auto_tmm: a.auto_tmm,
        }
    }

    /// The options of the request: everything as chosen, the files as ticked.
    pub fn options(&self, category: Option<String>) -> AddOptions {
        AddOptions {
            layout: Some(self.layout),
            auto_tmm: Some(self.auto_tmm),
            category,
            stop_condition: Some(self.stop),
            add_to_top: Some(self.top),
            skip_check: self.skip_check,
            files_chosen: true,
            ..AddOptions::default()
        }
    }
}

/// The files of a preview the excluded names leave out.
pub fn excluded(p: &Preview, a: &AddingSettings) -> BTreeSet<u32> {
    p.files
        .iter()
        .filter(|f| {
            bolttorrent_core::adding::is_excluded(&f.path, &a.excluded_names, a.exclude_no_extension)
        })
        .map(|f| f.index)
        .collect()
}

/// The category a new torrent is filed under by the names and files its categories take
/// (issue #19): the first in the list whose masks its name or one of the ticked files match.
/// The engine files it the same way when the dialog leaves it to it.
pub fn auto_category(categories: &[Category], p: &Preview, ticked: &BTreeSet<u32>) -> Option<String> {
    let core: Vec<bolttorrent_core::Category> = categories.iter().map(Category::to_core).collect();
    let files = p
        .files
        .iter()
        .filter(|f| ticked.contains(&f.index))
        .map(|f| f.path.as_slice());
    bolttorrent_core::category::auto_category(&core, &p.name, files)
}

/// The folder of automatic mode: the category's own (a subcategory takes its parent's with
/// its name added), else the download folder.
pub fn auto_folder(categories: &[Category], category: &str, download_dir: &str) -> String {
    if category.is_empty() {
        return download_dir.to_owned();
    }
    let core: Vec<bolttorrent_core::Category> = categories.iter().map(Category::to_core).collect();
    bolttorrent_core::adding::category_folder(&core, category, Some(download_dir.as_ref()))
        .map(|p| p.display().to_string())
        .unwrap_or_else(|| download_dir.to_owned())
}

/// The folder a category gives while none was chosen by hand: `auto_folder` in automatic mode;
/// else the category's own, or the download folder.
pub fn folder_of(auto: bool, categories: &[Category], category: &str, download_dir: &str) -> String {
    if auto {
        return auto_folder(categories, category, download_dir);
    }
    categories
        .iter()
        .find(|c| c.name == category)
        .and_then(|c| c.folder.clone().filter(|f| !f.is_empty()))
        .unwrap_or_else(|| download_dir.to_owned())
}

const LAYOUTS: [ContentLayout; 3] = [
    ContentLayout::Original,
    ContentLayout::Subfolder,
    ContentLayout::NoSubfolder,
];

const STOPS: [StopCondition; 3] = [
    StopCondition::None,
    StopCondition::MetadataReceived,
    StopCondition::FilesChecked,
];

pub fn layout_label(l: ContentLayout) -> &'static str {
    match l {
        ContentLayout::Original => L("Original", "Как в торренте"),
        ContentLayout::Subfolder => L("Create subfolder", "Создать подпапку"),
        ContentLayout::NoSubfolder => L("Don't create subfolder", "Без подпапки"),
    }
}

pub fn stop_label(s: StopCondition) -> &'static str {
    match s {
        StopCondition::None => L("None", "Нет"),
        StopCondition::MetadataReceived => L("Metadata received", "Получены метаданные"),
        StopCondition::FilesChecked => L("Files checked", "Файлы проверены"),
    }
}

impl GateView {
    /// The first line (issue #65): the category gives the folder under it, so it is chosen before. Nothing
    /// without categories.
    pub(super) fn render_category(
        &self,
        categories: &[Category],
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        if categories.is_empty() {
            return None;
        }
        let mut choices = vec![L("None", "Без категории").to_owned()];
        choices.extend(categories.iter().map(|c| c.name.clone()));
        let chosen = categories.iter().position(|c| c.name == self.category);
        let cats = categories.to_vec();
        let choice = select(
            "g-cat",
            &choices,
            chosen.map_or(0, |i| i + 1),
            30.,
            p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            Rc::new(move |this: &mut Self, i, _, cx| {
                this.cat_by_hand = true;
                this.category = match i {
                    0 => String::new(),
                    i => cats.get(i - 1).map(|c| c.name.clone()).unwrap_or_default(),
                };
                this.usual_folder(cx);
                cx.notify();
            }),
            self.menus.open == Some("g-cat"),
        );
        Some(
            div()
                .mb(px(8.))
                .flex()
                .items_center()
                .gap(px(10.))
                .text_size(theme::fs(13.))
                .text_color(p.text_2)
                .child(div().flex_shrink_0().child(L("Category", "Категория")))
                .child(choice),
        )
    }

    /// The options under «Ещё параметры»: what is chosen from a list in two columns (one, with
    /// bigger text), then what is ticked, then what the torrent is.
    pub(super) fn render_opts(
        &self,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let c = &self.adding;
        // A file from a link (issue #46) has a time to start, nothing of a torrent.
        let file = self.is_file();
        let column = theme::fs(13.) * (278. / 13.);
        let choice = |label: &'static str, el: AnyElement| {
            div()
                .flex_grow(1.)
                .flex_basis(column)
                .flex()
                .items_center()
                .justify_between()
                .gap(px(8.))
                .text_color(p.text_2)
                .child(div().flex_shrink_0().child(label))
                .child(el)
        };
        let ratios = ratio_choices(self.ratio);
        let labels: Vec<String> = ratios.iter().map(|r| ratio_label(*r)).collect();
        let ratio = select(
            "g-ratio",
            &labels,
            ratios.iter().position(|r| *r == self.ratio).unwrap_or(0),
            30.,
            p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            Rc::new(move |this: &mut Self, i, _, cx| {
                if let Some(r) = ratios.get(i) {
                    this.ratio = *r;
                }
                cx.notify();
            }),
            self.menus.open == Some("g-ratio"),
        );
        let start = check("g-start-now", self.start_now, false, L("Start now", "Начать сразу"), p)
            .tooltip(tip(L(
                "In its turn. Untick to add it paused.",
                "По очереди. Без галочки торрент добавится на паузе.",
            )))
            .on_click(cx.listener(|this, _, _, cx| {
                this.start_now = !this.start_now;
                cx.notify();
            }));
        let layouts: Vec<String> = LAYOUTS
            .iter()
            .map(|l| layout_label(*l).to_owned())
            .collect();
        let layout = select(
            "g-layout",
            &layouts,
            LAYOUTS.iter().position(|l| *l == c.layout).unwrap_or(0),
            30.,
            p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            Rc::new(|this: &mut Self, i, _, cx| {
                this.adding.layout = LAYOUTS[i];
                this.forget_root_box();
                cx.notify();
            }),
            self.menus.open == Some("g-layout"),
        );
        let stops: Vec<String> = STOPS.iter().map(|s| stop_label(*s).to_owned()).collect();
        let stop = select(
            "g-stop",
            &stops,
            STOPS.iter().position(|s| *s == c.stop).unwrap_or(0),
            30.,
            p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            Rc::new(|this: &mut Self, i, _, cx| {
                this.adding.stop = STOPS[i];
                cx.notify();
            }),
            self.menus.open == Some("g-stop"),
        );
        let auto = check(
            "g-auto",
            c.auto_tmm,
            false,
            L("Automatic management", "Автоуправление"),
            p,
        )
        .tooltip(tip(L(
            "The folder follows the category: its own folder, else the download folder. A new category later moves the files.",
            "Папка следует за категорией: её папка, иначе папка загрузок. Сменится категория — файлы переедут.",
        )))
        .on_click(cx.listener(move |this, _, _, cx| {
            this.adding.auto_tmm = !this.adding.auto_tmm;
            this.by_hand = false;
            this.usual_folder(cx);
            cx.notify();
        }));
        let top = check(
            "g-top",
            c.top,
            false,
            L("First in queue", "Первой в очереди"),
            p,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.adding.top = !this.adding.top;
            cx.notify();
        }));
        let skip = check(
            "g-skip",
            c.skip_check,
            false,
            L("Skip hash check", "Без проверки хешей"),
            p,
        )
        .tooltip(tip(L(
            "For files you already have: only a sample of pieces is read. A damaged piece outside the sample goes unnoticed.",
            "Для уже скачанных файлов: читается только выборка кусков. Повреждённый кусок вне выборки останется незамеченным.",
        )))
        .on_click(cx.listener(|this, _, _, cx| {
            this.adding.skip_check = !this.adding.skip_check;
            cx.notify();
        }));
        div()
            .mt(px(12.))
            .flex()
            .flex_col()
            .gap(px(12.))
            .text_size(theme::fs(13.))
            .children((!file).then(|| {
                div()
                    .flex()
                    .flex_wrap()
                    .gap_x(px(32.))
                    .gap_y(px(8.))
                    .child(choice(L("Seed up to", "Раздавать до"), ratio))
                    .child(choice(L("Layout", "Раскладка"), layout))
                    .child(choice(L("Stop when", "Остановить, когда"), stop))
            }))
            .child(
                div()
                    .id("g-checks")
                    .flex()
                    .flex_wrap()
                    .gap_x(px(20.))
                    .gap_y(px(8.))
                    .child(start)
                    .child(top)
                    .when(!file, |d| d.child(auto).child(skip)),
            )
            .children((!file).then(|| self.about_torrent(p, cx)).flatten())
            .into_any_element()
    }

    /// The rarest of all, last: which kind of torrent it is (BEP 52, its hashes under the pointer)
    /// and, for one that came by a link, its .torrent file.
    fn about_torrent(&self, p: &Palette, cx: &mut Context<Self>) -> Option<Div> {
        let pv = self.one.preview.as_ref()?;
        let format = pv.info_hash_v2.as_ref().map(|v2| {
            let (words, hashes) = if v2.starts_with(&pv.info_hash) {
                (L("Format: v2", "Формат: v2"), format!("v2 {v2}"))
            } else {
                (
                    L("Format: v1 and v2 (hybrid)", "Формат: v1 и v2 (гибрид)"),
                    format!("v1 {}\nv2 {v2}", pv.info_hash),
                )
            };
            div().id("g-bep52").text_color(p.text_3).child(words).tooltip(tip(hashes))
        });
        let save = (!matches!(self.one.source, Some(Source::File(_)))).then(|| {
            let words = L("Save .torrent…", "Сохранить .torrent…");
            btn("g-save", Btn::Ghost, Size::Sm, Some(glyph::SAVE), words, false, p)
                .on_click(cx.listener(|this, _, _, cx| this.save_torrent(cx)))
        });
        (format.is_some() || save.is_some()).then(|| {
            div().w_full().flex().items_center().gap(px(14.)).children(save).children(format)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The folder goes back to the download folder with the category, not only to another's.
    #[test]
    fn the_folder_follows_the_category_both_ways() {
        let cat = |name: &str, folder: Option<&str>| Category::new(name, folder.map(Into::into));
        let cats = [cat("Films", Some("D:\\Films")), cat("Films/Old", None), cat("Other", None)];
        for auto in [false, true] {
            assert_eq!(folder_of(auto, &cats, "Films", "D:\\dl"), "D:\\Films");
            assert_eq!(folder_of(auto, &cats, "Other", "D:\\dl"), "D:\\dl");
            assert_eq!(folder_of(auto, &cats, "", "D:\\dl"), "D:\\dl");
        }
        let old = format!("D:\\Films{}Old", std::path::MAIN_SEPARATOR);
        assert_eq!(folder_of(true, &cats, "Films/Old", "D:\\dl"), old);
        assert_eq!(folder_of(false, &cats, "Films/Old", "D:\\dl"), "D:\\dl");
    }
    use crate::api::PreviewFile;

    #[test]
    fn excluded_files_and_the_folder_of_automatic_mode() {
        let file = |i: u32, p: &str| PreviewFile {
            index: i,
            path: p.split('/').map(str::to_owned).collect(),
            length: 1,
        };
        let p = Preview {
            direct: None,
            info_hash: "h".into(),
            name: "n".into(),
            total_bytes: 3,
            private: false,
            tracker_hosts: Vec::new(),
            files: vec![
                file(0, "S/a.mkv"),
                file(1, "S/readme.txt"),
                file(2, "S/LICENSE"),
            ],
            multi_file: true,
            already: None,
            air: None,
            select_only: None,
            info_hash_v2: None,
        };
        let a = AddingSettings {
            excluded_names: vec!["*.txt".into()],
            exclude_no_extension: true,
            ..AddingSettings::default()
        };
        assert_eq!(excluded(&p, &a).into_iter().collect::<Vec<_>>(), [1, 2]);
        assert!(excluded(&p, &AddingSettings::default()).is_empty());
        let cats = vec![Category::new("Films", Some("E:\\Films".into()))];
        assert_eq!(auto_folder(&cats, "Films", "D:\\dl"), "E:\\Films");
        let old = format!("E:\\Films{}Old", std::path::MAIN_SEPARATOR);
        assert_eq!(auto_folder(&cats, "Films/Old", "D:\\dl"), old);
        assert_eq!(auto_folder(&cats, "", "D:\\dl"), "D:\\dl");
        let o = Choice::default().options(Some("Films".into()));
        assert!(o.files_chosen && o.category.as_deref() == Some("Films"));

        // Issue #19: the first category whose names or files match, by the ticked files.
        let mut video = Category::new("Video", None);
        video.rules.auto.files = vec!["*.mkv".into()];
        let mut texts = Category::new("Texts", None);
        texts.rules.auto.files = vec!["txt".into()];
        let mut pods = Category::new("Pods", None);
        pods.rules.auto.names = vec!["podcast".into()];
        let cats = [Category::new("Films", None), video, texts, pods];
        let all: BTreeSet<u32> = [0, 1, 2].into();
        assert_eq!(auto_category(&cats, &p, &all).as_deref(), Some("Video"));
        let no_video: BTreeSet<u32> = [1, 2].into();
        assert_eq!(auto_category(&cats, &p, &no_video).as_deref(), Some("Texts"));
        assert_eq!(auto_category(&cats, &p, &BTreeSet::new()), None);
        let named = Preview { name: "My Podcast 12".into(), ..p };
        assert_eq!(auto_category(&cats, &named, &BTreeSet::new()).as_deref(), Some("Pods"));
    }
}
