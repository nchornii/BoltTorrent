//! The menu of the folder's card: the download folder, the ones chosen last («Недавние папки»)
//! and those of the categories, each with what is free on its disk, and the system's picker.

use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::Duration,
};

use gpui_kit::{
    Anchor, AnyElement, App, AsyncApp, Bounds, Context, DismissEvent, Entity, FocusHandle,
    Focusable as _, InteractiveElement as _, IntoElement as _, ParentElement as _, Pixels,
    SharedString, Styled as _, Subscription, WeakEntity, Window, anchored,
    component::menu::{PopupMenu, PopupMenuItem},
    deferred, div, point,
    prelude::FluentBuilder as _,
    px,
};

use super::GateView;
use crate::{
    api::{Category, DirLook},
    format::bytes,
    i18n::{L, Lf},
    model_folders::same_folder,
    motion, theme,
};

/// Folders are looked at before the menu opens, but not waited for longer than this: a network
/// drive that went away keeps silent for seconds.
const PATIENCE: Duration = Duration::from_millis(150);

/// A folder the menu offers.
#[derive(Clone, Debug, PartialEq)]
struct Choice {
    folder: String,
    group: Group,
}

#[derive(Clone, Debug, PartialEq)]
enum Group {
    /// The download folder of Settings.
    Usual,
    Recent,
    /// Of the category of this name.
    Category(String),
}

/// What the disks said of the menu's folders, by their paths.
type Looks = Rc<RefCell<HashMap<String, DirLook>>>;

#[derive(Default)]
pub(super) struct FolderMenu {
    /// The card, as it was drawn last: the menu hangs from it.
    pub(super) card: Rc<Cell<Bounds<Pixels>>>,
    looks: Looks,
    /// The folders are being looked at; the number of that question.
    asked: Option<u64>,
    question: u64,
    open: Option<(Entity<PopupMenu>, Subscription)>,
    gone: Option<Entity<PopupMenu>>,
    /// What had the focus before the menu took it.
    back: Option<FocusHandle>,
}

impl FolderMenu {
    pub(super) fn is_open(&self) -> bool {
        self.open.is_some()
    }

    /// Esc: the menu goes, not the dialog. True when it was open.
    pub(super) fn close(&mut self, cx: &mut App) -> bool {
        self.asked = None;
        let Some((menu, _)) = &self.open else {
            return false;
        };
        menu.clone().update(cx, |_, cx| cx.emit(DismissEvent));
        true
    }
}

/// The folders to choose from: each once, the download folder first, then the last chosen, then
/// the categories' own. One a category has is offered as the category's.
fn choices(usual: &str, recent: &[String], categories: &[Category]) -> Vec<Choice> {
    let mut all: Vec<Choice> = Vec::new();
    let of_categories = categories
        .iter()
        .filter_map(|c| Some((c.name.clone(), c.folder.clone().filter(|f| !f.trim().is_empty())?)));
    let of_categories: Vec<(String, String)> = of_categories.collect();
    if !usual.is_empty() {
        all.push(Choice { folder: usual.to_owned(), group: Group::Usual });
    }
    for folder in recent {
        let known = all.iter().any(|c| same_folder(&c.folder, folder))
            || of_categories.iter().any(|(_, f)| same_folder(f, folder));
        if !known {
            all.push(Choice { folder: folder.clone(), group: Group::Recent });
        }
    }
    all.extend(of_categories.into_iter().map(|(name, folder)| Choice {
        folder,
        group: Group::Category(name),
    }));
    all
}

/// A path for a menu's line: its beginning and its end.
fn shortened(path: &str) -> String {
    const MOST: usize = 46;
    let chars: Vec<char> = path.chars().collect();
    if chars.len() <= MOST {
        return path.to_owned();
    }
    let (begin, end) = (&chars[..14], &chars[chars.len() - (MOST - 15)..]);
    begin.iter().chain(&['…']).chain(end).collect()
}

/// A line of the menu: the folder, and on the right what is free there, or that its disk is away.
/// `of`: the name it goes by, before it. `first`: the line that says what the numbers are.
fn line(of: Option<&str>, folder: &str, first: bool, looks: &Looks) -> PopupMenuItem {
    let (looks, path) = (looks.clone(), folder.to_owned());
    let folder = SharedString::from(shortened(folder));
    let of = of.map(|s| SharedString::from(s.to_owned()));
    let name = SharedString::from(match &of {
        Some(of) => format!("{of}, {path}"),
        None => path.clone(),
    });
    PopupMenuItem::element(move |_, cx| {
        let p = theme::colors(cx);
        let look = looks.borrow().get(&path).copied();
        let away = look.is_some_and(|l| !l.drive);
        let right = match look {
            Some(l) if !l.drive => L("not connected", "не подключён").to_owned(),
            Some(DirLook { free: Some(free), .. }) if !first => bytes(free),
            Some(DirLook { free: Some(free), .. }) => {
                Lf!("{size} free", "свободно {size}", size = bytes(free))
            }
            _ => String::new(),
        };
        let selector = format!("fm-{path}");
        div()
            .debug_selector(move || selector)
            .flex_1()
            .min_w_0()
            .min_h(theme::menu_line(&p))
            .flex()
            .items_center()
            .gap(px(8.))
            .when_some(of.clone(), |d, of| {
                d.child(div().flex_shrink_0().max_w(px(160.)).truncate().child(of))
            })
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .truncate()
                    .when(of.is_some() && !away, |d| d.text_color(p.text_3))
                    .child(folder.clone()),
            )
            .child(
                div()
                    .flex_shrink_0()
                    .pl(px(12.))
                    .text_size(theme::fs(12.))
                    .font_features(theme::tnum())
                    .text_color(if away { p.faint } else { p.text_3 })
                    .child(right),
            )
    })
    .accessibility_label(name)
}

/// A line of plain words; `id` is for the tests.
fn words(id: &'static str, text: &'static str) -> PopupMenuItem {
    PopupMenuItem::element(move |_, cx| {
        let h = theme::menu_line(&theme::colors(cx));
        div().debug_selector(move || id.into()).min_h(h).flex().items_center().child(text)
    })
    .accessibility_label(text)
}

impl GateView {
    fn folder_choices(&self, cx: &App) -> Vec<Choice> {
        let m = self.model.read(cx);
        let usual = m.app.as_ref().map_or("", |a| a.download_dir.as_str());
        let categories = m.snap.as_deref().map(|s| s.settings.categories.as_slice());
        choices(usual, &m.prefs.recent_folders, categories.unwrap_or_default())
    }

    /// Whether the card opens the menu: there is another folder to offer than the one it shows.
    pub(super) fn offers_folders(&self, cx: &App) -> bool {
        self.folder_choices(cx).iter().any(|c| !same_folder(&c.folder, &self.folder))
    }

    /// A press on the card: the menu, or the system's picker when there is nothing to offer.
    pub(super) fn press_folder(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        // The press that closes it is the menu's own: it has closed by then.
        if self.folders.gone.is_some() || self.folders.asked.is_some() {
            return;
        }
        if self.folders.close(cx) {
            return;
        }
        let choices = self.folder_choices(cx);
        if !self.offers_folders(cx) {
            return self.pick_folder(cx);
        }
        let folders = &mut self.folders;
        folders.question += 1;
        folders.asked = Some(folders.question);
        let (question, looks) = (folders.question, folders.looks.clone());
        looks.borrow_mut().clear();
        let backend = self.model.read(cx).backend();
        let mut answers = Vec::new();
        for c in &choices {
            // Never by writing into it: the menu only offers.
            let call = backend.look_at_dir(&c.folder, false);
            let (looks, folder) = (looks.clone(), c.folder.clone());
            answers.push(cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
                let Ok(look) = call.await else { return };
                looks.borrow_mut().insert(folder, look);
                // One that answers late still says so in the open menu.
                let _ = this.update(cx, |this, cx| {
                    if let Some((menu, _)) = &this.folders.open {
                        menu.update(cx, |_, cx| cx.notify());
                    }
                });
            }));
        }
        let patience = cx.background_executor().timer(PATIENCE);
        cx.spawn_in(window, async move |this, cx| {
            let all = futures::future::join_all(answers);
            futures::future::select(std::pin::pin!(all), std::pin::pin!(patience)).await;
            let _ = this.update_in(cx, |this, window, cx| {
                if this.folders.asked == Some(question) {
                    this.folders.asked = None;
                    this.open_folders(choices, window, cx);
                }
            });
        })
        .detach();
    }

    fn open_folders(&mut self, choices: Vec<Choice>, window: &mut Window, cx: &mut Context<Self>) {
        let looks = self.folders.looks.clone();
        let look = |c: &Choice| looks.borrow().get(&c.folder).copied();
        // Deleted since: nothing to go to. One whose disk is away may come back, and says so.
        let left: Vec<Choice> = choices
            .into_iter()
            .filter(|c| c.group != Group::Recent || look(c).is_none_or(|l| l.there || !l.drive))
            .collect();
        let now = self.folder.clone();
        let here = left.iter().position(|c| same_folder(&c.folder, &now));
        let any_recent = !self.model.read(cx).prefs.recent_folders.is_empty();
        let remembers = self.model.read(cx).prefs.remembers_download_folder();
        let width = self.folders.card.get().size.width.max(px(320.));
        let view = cx.entity();
        let model = self.model.clone();
        let menu = PopupMenu::build(window, cx, move |menu, _, _| {
            let mut menu = menu;
            let mut title = None;
            for (i, c) in left.into_iter().enumerate() {
                let head = match &c.group {
                    Group::Usual => None,
                    Group::Recent => Some(L("Recent", "Недавние")),
                    Group::Category(_) => Some(L("Categories", "Категории")),
                };
                if head != title {
                    title = head;
                    if let Some(head) = head {
                        menu = menu.separator().item(theme::menu_title(head));
                    }
                }
                let of = match &c.group {
                    Group::Usual => Some(L("Download folder", "Папка загрузок")),
                    Group::Recent => None,
                    Group::Category(name) => Some(name.as_str()),
                };
                let away = looks.borrow().get(&c.folder).is_some_and(|l| !l.drive);
                let on = here == Some(i);
                let item = line(of, &c.folder, i == 0, &looks)
                    .checked(on)
                    .icon(theme::menu_icon(None, on))
                    .disabled(away);
                let view = view.clone();
                menu = menu.item(item.on_click(move |_, _, cx| {
                    view.update(cx, |this, cx| this.take_choice(c.clone(), cx));
                }));
            }
            let picker = view.clone();
            menu = menu.separator().item(
                words("fm-pick", L("Another folder…", "Другая папка…"))
                    .icon(theme::menu_icon(Some("folder-open"), false))
                    .on_click(move |_, _, cx| {
                        picker.update(cx, |this, cx| this.pick_folder(cx));
                    }),
            );
            let m = model.clone();
            menu = menu.item(
                words("fm-remember", L("Remember folder", "Запоминать папку"))
                    .checked(remembers)
                    .icon(theme::menu_icon(None, remembers))
                    .on_click(move |_, _, cx| {
                        m.update(cx, |m, cx| {
                            m.set_remember_download_folder(!remembers, None, cx);
                        });
                    }),
            );
            if any_recent {
                let m = model.clone();
                menu = menu.item(
                    words("fm-clear", L("Clear recent folders", "Очистить недавние"))
                        .icon(theme::menu_icon(None, false))
                        .on_click(move |_, _, cx| m.update(cx, |m, cx| m.clear_recent_folders(cx))),
                );
            }
            // A dozen of folders with the commands under them, and no bar in most windows.
            menu.min_w(width).max_w(width).max_h(px(560.)).scrollable(true)
        });
        let sub = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, window, cx| {
            let folders = &mut this.folders;
            folders.gone = folders.open.take().map(|(menu, _)| menu);
            if let Some(back) = folders.back.take() {
                window.focus(&back, cx);
            }
            cx.notify();
        });
        let focus = menu.read(cx).focus_handle(cx);
        self.folders.back = window.focused(cx);
        window.focus(&focus, cx);
        self.folders.open = Some((menu, sub));
        cx.notify();
    }

    fn take_choice(&mut self, c: Choice, cx: &mut Context<Self>) {
        match &c.group {
            // Its folder is the category's, so it is filed there too.
            Group::Category(name) => {
                self.category.clone_from(name);
                self.cat_by_hand = true;
                self.by_hand = false;
                self.usual_folder(cx);
                cx.notify();
            }
            _ => self.take_folder(c.folder, cx),
        }
    }

    /// A folder chosen by hand: a category does not move it any more.
    pub(super) fn take_folder(&mut self, folder: String, cx: &mut Context<Self>) {
        self.folder = folder;
        self.by_hand = true;
        self.adding.auto_tmm = false;
        self.look_at_folder(cx);
        cx.notify();
    }

    fn pick_folder(&mut self, cx: &mut Context<Self>) {
        self.pick(true, cx, |this, f, cx| this.take_folder(f, cx));
    }

    /// The menu this frame, under the card; none once it has left.
    pub(super) fn folder_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        let open = self.folders.is_open();
        let v = motion::presence(window, cx, "g-folders-pop", open, motion::POP_IN, motion::POP_OUT);
        if v.is_none() {
            self.folders.gone = None;
        }
        let menu = match &self.folders.open {
            Some((menu, _)) => menu.clone(),
            None => self.folders.gone.clone()?,
        };
        let v = v?;
        let card = self.folders.card.get();
        let shown = div()
            .relative()
            .debug_selector(|| "g-folders".into())
            .child(menu)
            // On its way out it is only a picture: it takes no clicks.
            .when(!open, |d| d.child(div().absolute().inset_0().occlude()));
        Some(
            deferred(
                anchored()
                    .anchor(Anchor::TopLeft)
                    .position(point(card.left(), card.bottom() + px(4.)))
                    .snap_to_window_with_margin(px(8.))
                    .child(motion::drop(shown, v, false)),
            )
            .with_priority(2)
            .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_folder_is_offered_once() {
        let folder = |s: &str| s.replace('\\', std::path::MAIN_SEPARATOR_STR);
        let cats = [
            Category::new("Films", Some(folder("E:\\Films"))),
            Category::new("Files", None),
            Category::new("Old", Some(String::new())),
        ];
        let recent = ["E:\\Series", "E:\\Films", "D:\\Downloads"].map(folder);
        let all = choices(&folder("D:\\Downloads"), &recent, &cats);
        let seen: Vec<(String, Group)> = all.into_iter().map(|c| (c.folder, c.group)).collect();
        assert_eq!(
            seen,
            [
                (folder("D:\\Downloads"), Group::Usual),
                (folder("E:\\Series"), Group::Recent),
                (folder("E:\\Films"), Group::Category("Films".into())),
            ]
        );
    }

    #[test]
    fn a_long_path_keeps_both_ends() {
        let long = format!("E:\\Video\\{}\\Season 1", "x".repeat(80));
        let short = shortened(&long);
        assert_eq!(short.chars().count(), 46);
        assert!(short.starts_with("E:\\Video\\") && short.ends_with("\\Season 1"));
        assert_eq!(shortened("E:\\Video"), "E:\\Video");
    }
}
