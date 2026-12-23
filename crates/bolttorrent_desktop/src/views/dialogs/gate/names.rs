//! The names of the files and folders in the add dialog's tree (issue #40): renamed there, by the
//! pencil, a right click or F2, before the download starts. The torrent gets them with the add, so
//! its files are looked for and made under these names from the first byte. Intake only: Air seeds
//! the person's own files as they are called.
//!
//! The torrent's own folder is the first line, with the path of nothing: what it is called is kept
//! apart (`root.rs`), for it is no part of the torrent's paths.

use std::{cell::Cell, collections::HashMap, rc::Rc, time::Duration};

use bolttorrent_core::names::{FileNames, stem_len};
use gpui_kit::{
    AnyElement, App, AppContext as _, AsyncApp, Context, Div, Entity, FocusHandle, Focusable as _,
    FontWeight, InteractiveElement as _, IntoElement, KeyDownEvent, MouseButton, MouseDownEvent,
    ParentElement as _, Pixels, Point, SharedString, StatefulInteractiveElement as _, Styled as _,
    Subscription, WeakEntity, Window, anchored, canvas,
    component::input::{InputEvent, InputState},
    deferred, div, point, px,
};

use super::{GateView, files::Listed};
use crate::{
    api::{Kind, Preview},
    format::count,
    i18n::{L, Lf, plural},
    present::engine_text,
    theme::{self, Palette, glyph},
    views::{
        details::ui,
        dialogs::{self, field_err, tip},
        list::actions::RenameTorrent,
        tree::Node,
    },
};

/// A name being changed: a box in place of it.
struct Editing {
    path: Vec<String>,
    input: Entity<InputState>,
    error: Option<String>,
    /// The name `error` is about.
    refused: String,
    _sub: Subscription,
}

/// The menu a right click opens on a line.
struct Menu {
    at: Point<Pixels>,
    path: Vec<String>,
    /// It takes the focus when it is drawn, so Esc reaches it.
    focus: FocusHandle,
    focused: Cell<bool>,
}

pub(super) struct Names {
    files: FileNames,
    /// The folders under another name than the torrent's own, by their paths now.
    folders: HashMap<Vec<String>, String>,
    editing: Option<Editing>,
    menu: Option<Menu>,
    /// The line whose name was changed last and the focus it takes then: the keys go on from it.
    last: Option<Vec<String>>,
    focus: FocusHandle,
    /// The line being changed, or changed just now, comes into sight once: its box, what is wrong
    /// with the name, the place it has by the new name.
    show: Rc<Cell<bool>>,
    /// The list scrolls in a box of its own (`ROWS_GROW`).
    pub(super) in_a_box: bool,
    /// Files that lie in the folder already, by the names they are to get, with their size there.
    there: HashMap<u32, u64>,
    /// The folder and the names (`rev`) `there` was asked for, and the number of that question.
    asked: Option<(String, u64)>,
    question: u64,
    rev: u64,
}

impl Names {
    pub(super) fn new(cx: &mut Context<GateView>) -> Self {
        Self {
            files: FileNames::default(),
            folders: HashMap::new(),
            editing: None,
            menu: None,
            last: None,
            focus: cx.focus_handle().tab_index(0).tab_stop(true),
            show: Rc::default(),
            in_a_box: false,
            there: HashMap::new(),
            asked: None,
            question: 0,
            rev: 0,
        }
    }

    /// Another torrent, or none: `preview`'s own names. `ending` marks unfinished files.
    pub(super) fn reset(&mut self, preview: Option<&Preview>, ending: &str) {
        let files = preview.into_iter().flat_map(|p| &p.files);
        self.files = FileNames::new(files.map(|f| (f.index as usize, f.path.clone())))
            .with_ending(ending);
        self.folders.clear();
        self.last = None;
        self.look_again();
    }

    /// The same torrent, read once more: its names stay as they were given, its folder is looked
    /// at afresh.
    pub(super) fn look_again(&mut self) {
        self.editing = None;
        self.menu = None;
        self.there.clear();
        self.asked = None;
        self.question += 1;
    }

    pub(super) fn path(&self, index: u32) -> Option<&[String]> {
        self.files.path(index as usize)
    }

    /// The names of the add (`AddOptions::renames`).
    pub(super) fn chosen(&self) -> std::collections::BTreeMap<usize, Vec<String>> {
        self.files.chosen().clone()
    }

    /// The box a name is being changed in.
    pub(super) fn input(&self) -> Option<&Entity<InputState>> {
        self.editing.as_ref().map(|e| &e.input)
    }

    /// The line of a file that is alone is on screen: its name is being changed, or was.
    pub(super) fn shows_alone(&self) -> bool {
        self.editing.is_some() || self.last.is_some()
    }

    pub(super) fn menu_open(&self) -> bool {
        self.menu.is_some()
    }

    /// The box holds a name that cannot be: nothing starts before it is put right.
    pub(super) fn refused(&self) -> bool {
        self.editing.as_ref().is_some_and(|e| e.error.is_some())
    }

    /// The line that is drawn wherever it is: its box, or its focus, must not go.
    pub(super) fn held(&self, window: &Window) -> Option<&[String]> {
        match &self.editing {
            Some(e) => Some(&e.path),
            None => (self.last.as_deref())
                .filter(|_| self.show.get() || self.focus.is_focused(window)),
        }
    }

    /// The torrent's own name of a file, or of a folder (`file` None), that has another one.
    fn own_name(&self, path: &[String], file: Option<u32>) -> Option<&str> {
        match file {
            Some(index) => self.files.own_file_name(index as usize),
            None => self.folders.get(path).map(String::as_str),
        }
    }
}

impl GateView {
    /// Names can be changed: a download that is not in the list yet.
    pub(super) fn can_rename(&self) -> bool {
        self.kind == Kind::Intake && self.one.preview.as_ref().is_some_and(|p| p.already.is_none())
    }

    /// The files of `preview` under the names they have now. For Air they are the torrent's own.
    pub(super) fn list_files(&mut self, preview: &Preview) {
        let names = (self.kind == Kind::Intake).then_some(&self.one.names);
        self.one.listed = Rc::new(Listed::of(preview, names));
    }

    /// The torrent's own name for a line that has another one: of a file, or of a folder (`file`
    /// None).
    fn own_name(&self, path: &[String], file: Option<u32>) -> Option<String> {
        if path.is_empty() {
            return self.own_changed();
        }
        self.one.names.own_name(path, file).map(str::to_owned)
    }

    /// After a change of names: the tree is put together anew, the folders opened or closed by
    /// hand stay so.
    fn names_changed(&mut self, cx: &mut Context<Self>) {
        self.one.names.folders = self.one.names.files.folders();
        self.one.names.rev += 1;
        let Some(preview) = self.one.preview.clone() else {
            return;
        };
        // A folder is known by its place among the others, which a name changes: by a file in it
        // and how deep it is, it is found again.
        let before = self.one.listed.clone();
        let toggled: Vec<(u32, usize)> = self
            .one
            .toggled
            .iter()
            .filter_map(|id| {
                let node = before.top.as_ref()?.find(id)?;
                Some((node.first()?.index, node.path()?.len()))
            })
            .collect();
        self.list_files(&preview);
        if let Some(listed) = Rc::get_mut(&mut self.one.listed) {
            listed.opened_as(&before);
        }
        self.find_again(cx);
        self.one.toggled = toggled
            .into_iter()
            .filter_map(|(file, depth)| {
                let path = self.one.names.path(file)?.get(..depth)?;
                Some(self.one.listed.top.as_ref()?.at(path)?.id.clone())
            })
            .collect();
        cx.notify();
    }

    /// Turns the name of `path` into a box with it, the name before a file's ending selected.
    pub(super) fn start_name(&mut self, path: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let name = path.last().cloned().unwrap_or_else(|| self.own_folder());
        self.name_box(path, name, window, cx);
    }

    /// F2 with no line under the keys: the name of a torrent of one file.
    pub(super) fn rename_alone(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.file_alone().is_some() {
            let path = self.one.listed.files[0].path.clone();
            self.start_name(path, window, cx);
        }
    }

    /// The layout gives the download no folder of its own any more: nor a name to be put right.
    pub(super) fn forget_root_box(&mut self) {
        if self.own_default().is_none() {
            self.one.names.editing.take_if(|e| e.path.is_empty());
        }
    }

    fn name_box(
        &mut self,
        path: Vec<String>,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // One at a time: a name typed before is taken first, or stays to be put right.
        let open = self.one.names.editing.as_ref().is_some_and(|e| e.path == path);
        if open || self.busy || !self.can_rename() || !self.take_name(cx) {
            return;
        }
        let there = |p: &[String]| (self.one.listed.top.as_ref()).is_some_and(|top| top.at(p).is_some());
        let folder = path.is_empty() || there(&path);
        if path.is_empty() && self.own_default().is_none()
            || !folder && !self.one.listed.files.iter().any(|f| f.path == path)
        {
            // The name just taken was of a folder over it: the line has another path now.
            return;
        }
        self.unfold_to(&path);
        let stem = if folder { text.len() } else { stem_len(&text) };
        let input = cx.new(|cx| InputState::new(window, cx).default_value(text));
        let sub = cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, window, cx| match ev {
            InputEvent::PressEnter { .. } => {
                if this.take_name(cx) {
                    this.back_to_line(window, cx);
                }
            }
            // A click elsewhere takes the name too, «Скачать» first of all: nothing typed is
            // lost without a word, and one that cannot be stays with the reason.
            InputEvent::Blur => {
                this.take_name(cx);
            }
            InputEvent::Change => {
                if let Some(e) = &mut this.one.names.editing
                    && e.error.is_some()
                    && e.input.read(cx).value() != e.refused.as_str()
                {
                    e.error = None;
                    cx.notify();
                }
            }
            _ => {}
        });
        input.update(cx, |s, cx| {
            s.focus(window, cx);
            s.set_selected_range(0..stem, cx);
        });
        self.one.names.editing = Some(Editing {
            path,
            input,
            error: None,
            refused: String::new(),
            _sub: sub,
        });
        self.one.names.show.set(true);
        cx.notify();
    }

    /// Opens the folders over the line at `path`.
    fn unfold_to(&mut self, path: &[String]) {
        let listed = self.one.listed.clone();
        let Some(top) = &listed.top else { return };
        for depth in 0..path.len() {
            let Some(dir) = (if depth == 0 { Some(top) } else { top.at(&path[..depth]) }) else {
                return;
            };
            if !self.is_open(&dir.id, depth) && !self.one.toggled.remove(&dir.id) {
                self.one.toggled.insert(dir.id.clone());
            }
        }
    }

    /// Takes the name in the box, if one is open. False: it cannot be, the box stays and says why.
    pub(super) fn take_name(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(e) = &self.one.names.editing else {
            return true;
        };
        let name = e.input.read(cx).value().to_string();
        let mut path = e.path.clone();
        let root = path.is_empty();
        let refused = if root {
            self.take_root(&name).err().map(str::to_owned)
        } else if path.last() == Some(&name) {
            None
        } else {
            let renamed = self.one.names.files.rename(&path, &name);
            renamed.err().map(|why| engine_text(&format!("{why:#}")))
        };
        if let Some(why) = refused {
            if let Some(e) = &mut self.one.names.editing {
                (e.error, e.refused) = (Some(why), name);
            }
            self.one.names.show.set(true);
            cx.notify();
            return false;
        }
        self.one.names.editing = None;
        let same = root || path.last() == Some(&name);
        if let Some(last) = path.last_mut() {
            *last = name;
        }
        self.one.names.last = Some(path);
        if !same {
            self.names_changed(cx);
        }
        cx.notify();
        true
    }

    /// Esc: the name stays as it was before the box.
    fn drop_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(e) = self.one.names.editing.take() {
            self.one.names.last = Some(e.path);
            self.back_to_line(window, cx);
        }
    }

    /// The keys go on from the line whose name was changed last.
    fn back_to_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.one.names.show.set(true);
        dialogs::focus_later(self.one.names.focus.clone(), window, cx);
        cx.notify();
    }

    /// The folder at `path` opens or closes: a refused name in it would hold the start back out of
    /// sight, so it goes.
    pub(super) fn leave_names(&mut self, path: &[String]) {
        if self.one.names.refused() {
            self.one.names.editing.take_if(|e| e.path != path && e.path.starts_with(path));
        }
    }

    /// Esc in the dialog closes a line's menu first, or a refused name's box the caret has left.
    pub(super) fn close_names(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.one.names.menu.is_some() {
            self.close_menu(window, cx);
            return true;
        }
        let refused = self.one.names.refused() && window.last_input_was_keyboard();
        if refused {
            self.drop_name(window, cx);
        }
        refused
    }

    /// The file or the folder at `path` is called as in the torrent again. When another file has
    /// taken that name, a box with it opens and says so.
    fn put_back(&mut self, path: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        if !self.can_rename() || !self.take_name(cx) {
            return;
        }
        if path.is_empty() {
            self.one.root_name = None;
            self.one.names.last = Some(path);
            self.back_to_line(window, cx);
            return;
        }
        let Some(own) = self.one.names.files.own_name(&path).map(str::to_owned) else {
            return;
        };
        if self.one.names.files.put_back(&path).is_err() {
            self.name_box(path, own, window, cx);
            self.take_name(cx);
            return;
        }
        let mut path = path;
        if let Some(last) = path.last_mut() {
            *last = own;
        }
        self.one.names.last = Some(path);
        self.back_to_line(window, cx);
        self.names_changed(cx);
    }

    /// `--rename`: names given, for pictures. "a/b.mkv=c.mkv", several separated by "|"; "?"
    /// before the name leaves it in its box, "!" tries to take it from there.
    pub(super) fn names_for_pictures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let m = self.model.read(cx);
        if self.one.preview.is_none() || m.gate_names.is_none() && m.gate_folder_name.is_none() {
            return;
        }
        let (given, folder) =
            self.model.update(cx, |m, _| (m.gate_names.take(), m.gate_folder_name.take()));
        // `--folder-name`: its own folder's, the line without a path.
        let folder = folder.map(|name| (String::new(), name));
        let given = given.unwrap_or_default();
        let given = given.split('|').filter_map(|one| one.split_once('='));
        let given = given.map(|(at, name)| (at.to_owned(), name.to_owned()));
        for (at, name) in folder.into_iter().chain(given) {
            let path: Vec<String> = at.split('/').filter(|p| !p.is_empty()).map(str::to_owned).collect();
            let typed = name.strip_prefix(['?', '!']);
            self.name_box(path, typed.unwrap_or(&name).to_owned(), window, cx);
            if !name.starts_with('?') {
                self.take_name(cx);
            }
        }
    }

    // ---- the lines of the tree ----------------------------------------------------------------

    /// What makes the line at `path` renamable: its menu and F2.
    pub(super) fn name_line(
        &self,
        row: gpui_kit::Stateful<Div>,
        path: Vec<String>,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<Div> {
        if !self.can_rename() {
            return row;
        }
        let of_menu = path.clone();
        let show = self.show_line(&path, cx);
        row.children(show).on_mouse_down(
            MouseButton::Right,
            cx.listener(move |this, e: &MouseDownEvent, _, cx| {
                this.one.names.menu = Some(Menu {
                    at: e.position,
                    path: of_menu.clone(),
                    focus: cx.focus_handle(),
                    focused: Cell::new(false),
                });
                cx.notify();
            }),
        )
        .on_action(cx.listener(move |this, _: &RenameTorrent, window, cx| {
            this.start_name(path.clone(), window, cx)
        }))
    }

    /// Scrolls the line at `path` into sight when it was just changed or its box opened.
    fn show_line(&self, path: &[String], cx: &mut Context<Self>) -> Option<impl IntoElement + use<>> {
        let now = self.one.names.editing.as_ref().map(|e| &e.path).or(self.one.names.last.as_ref())?;
        if now != path || !self.one.names.show.get() {
            return None;
        }
        let show = self.one.names.show.clone();
        let list = self.one.names.in_a_box.then(|| self.files_scroll.clone());
        let body = self.body_scroll.clone();
        let view = cx.entity_id();
        let scroll = move |line: gpui_kit::Bounds<Pixels>, window: &mut Window, _: &mut App| {
            if !show.replace(false) {
                return;
            }
            // The list in its box first, then the dialog with the line where the list puts it.
            let mut moved = 0.;
            for scroll in list.iter().chain([&body]) {
                let (view, offset) = (scroll.bounds(), scroll.offset());
                let y = theme::scroll_to_show(
                    (view.top().as_f32(), view.bottom().as_f32()),
                    (line.top().as_f32() + moved, line.bottom().as_f32() + moved),
                    offset.y.as_f32(),
                    scroll.max_offset().y.as_f32(),
                );
                if let Some(y) = y {
                    moved += y - offset.y.as_f32();
                    scroll.set_offset(point(offset.x, px(y)));
                }
            }
            if moved != 0. {
                window.on_next_frame(move |_, cx| cx.notify(view));
            }
        };
        Some(canvas(scroll, |_, _, _, _| {}).absolute().top_0().left_0().size_full())
    }

    /// The tick of a line takes the focus back once its name was changed.
    pub(super) fn name_focus(
        &self,
        tick: gpui_kit::Stateful<Div>,
        path: &[String],
    ) -> gpui_kit::Stateful<Div> {
        if self.one.names.last.as_deref() == Some(path) {
            tick.track_focus(&self.one.names.focus)
        } else {
            tick
        }
    }

    /// The pencil after a name, under the pointer over its line (`group`), and, after one that is
    /// not the torrent's own, the way back to it. `file`: the file's index, None for a folder. With
    /// the keys it is F2 on the line: the pencil is no stop of its own.
    pub(super) fn name_buttons(
        &self,
        path: &[String],
        file: Option<u32>,
        group: &SharedString,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if !self.can_rename() {
            return Vec::new();
        }
        // By the file, or by the folder's path: the line keeps its buttons when others change.
        let key = match file {
            Some(index) => index.to_string(),
            None if path.is_empty() => "root".to_owned(),
            None => path.join("/"),
        };
        let name = path.last().cloned().unwrap_or_else(|| self.own_folder());
        let (at, back_to) = (path.to_vec(), path.to_vec());
        let pencil: SharedString = format!("g-ren-{key}").into();
        let words = match file.is_none() {
            true => Lf!("Rename the folder “{name}”", "Переименовать папку «{name}»"),
            false => Lf!("Rename “{name}”", "Переименовать «{name}»"),
        };
        let mut buttons = vec![
            ui::icon_button(pencil.clone(), glyph::RENAME, true, &words, p)
                .debug_selector(move || pencil.to_string())
                .tab_stop(false)
                .opacity(0.)
                .group_hover(group.clone(), |s| s.opacity(1.))
                .flex_shrink_0()
                .text_color(p.text_3)
                .on_click(cx.listener(move |this, _, window, cx| {
                    // Not the tick of the row it sits in.
                    cx.stop_propagation();
                    this.start_name(at.clone(), window, cx);
                }))
                .into_any_element(),
        ];
        if let Some(own) = self.own_name(path, file) {
            let id: SharedString = format!("g-back-{key}").into();
            buttons.push(
                dialogs::icon_button(
                    id.clone(),
                    theme::svg_icon_inherit("undo-2", 12.),
                    26.,
                    26.,
                    6.,
                    p.text_3,
                    p.text,
                    p,
                )
                .debug_selector(move || id.to_string())
                .tooltip(tip(back_words(&own)))
                .on_click(cx.listener(move |this, _, window, cx| {
                    cx.stop_propagation();
                    this.put_back(back_to.clone(), window, cx);
                }))
                .into_any_element(),
            );
        }
        buttons
    }

    /// The box in place of the name at `path`, while it is being changed, and under it what is
    /// wrong with the name.
    pub(super) fn name_field(
        &self,
        path: &[String],
        window: &Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<Div> {
        let e = self.one.names.editing.as_ref().filter(|e| e.path == path)?;
        let focused = e.input.focus_handle(cx).is_focused(window);
        let mut input = ui::input(&e.input, focused, p);
        if e.error.is_some() {
            input = input.border_color(p.red);
        }
        Some(
            div()
                .debug_selector(|| "g-name-box".into())
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .py(px(2.))
                // Esc drops the new name here, not the whole dialog.
                .on_action(cx.listener(|this, _: &crate::app::CloseTop, window, cx| {
                    this.drop_name(window, cx)
                }))
                .child(input)
                .children(e.error.clone().map(|why| {
                    // Not in the weight of a folder's name.
                    field_err(why, p)
                        .mt(px(2.))
                        .font_weight(FontWeight::NORMAL)
                        .debug_selector(|| "g-name-err".into())
                })),
        )
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.one.names.menu.take().is_some() {
            window.focus(&self.focus.handle, cx);
            cx.notify();
        }
    }

    /// The menu of a line over everything, with a clear layer that closes it on a click.
    pub(super) fn names_menu(
        &self,
        window: &Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let menu = self.one.names.menu.as_ref()?;
        let vp = window.viewport_size();
        let item = |id: &'static str, label: &str| {
            ui::popup_item(id, label, false, true, p).debug_selector(move || id.into())
        };
        let path = menu.path.clone();
        let mut card = ui::popup_card("g-menu", 200., true, p).child(
            item("g-menu-rename", L("Rename…", "Переименовать…")).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.one.names.menu = None;
                    this.start_name(path.clone(), window, cx);
                },
            )),
        );
        let own = match menu.path.as_slice() {
            [] => self.own_changed(),
            path => self.one.names.files.own_name(path).map(str::to_owned),
        };
        if let Some(own) = own {
            let path = menu.path.clone();
            card = card.child(
                item("g-menu-back", &back_words(&shortened(&own))).on_click(
                    cx.listener(move |this, _, window, cx| {
                        this.one.names.menu = None;
                        this.put_back(path.clone(), window, cx);
                    }),
                ),
            );
        }
        if !menu.focused.replace(true) {
            let f = menu.focus.clone();
            cx.defer_in(window, move |_, window, cx| window.focus(&f, cx));
        }
        let card = card
            .track_focus(&menu.focus)
            .on_action(cx.listener(|this, _: &crate::app::CloseTop, window, cx| {
                this.close_menu(window, cx)
            }))
            .on_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                if e.keystroke.key == "escape" {
                    cx.stop_propagation();
                    this.close_menu(window, cx);
                }
            }));
        let close = |button| {
            (button, cx.listener(|this: &mut Self, _: &MouseDownEvent, window, cx| {
                this.close_menu(window, cx)
            }))
        };
        let (left, right) = (close(MouseButton::Left), close(MouseButton::Right));
        let smoke = div()
            .id("g-menu-smoke")
            .occlude()
            .w(vp.width)
            .h(vp.height)
            .on_mouse_down(left.0, left.1)
            .on_mouse_down(right.0, right.1);
        Some(
            div()
                .child(
                    deferred(anchored().position(point(px(0.), px(0.))).child(smoke))
                        .with_priority(2),
                )
                .child(
                    deferred(
                        anchored().position(menu.at).snap_to_window_with_margin(px(4.)).child(card),
                    )
                    .with_priority(3),
                )
                .into_any_element(),
        )
    }

    // ---- files that are there already ---------------------------------------------------------

    /// Asks which of the files lie in the folder they go to already, when that folder or a name
    /// is another one than before.
    pub(super) fn look_there(&mut self, cx: &mut Context<Self>) {
        // On its way out the dialog stays as it was.
        if self.model.read(cx).gate.is_none() {
            return;
        }
        let wanted = self.can_rename() && !self.one.loading && !self.folder.is_empty();
        let want = wanted.then(|| (self.goes_to(cx).display().to_string(), self.one.names.rev));
        if want == self.one.names.asked {
            return;
        }
        self.one.names.asked = want.clone();
        self.one.names.question += 1;
        let Some((folder, _)) = want else {
            self.one.names.there.clear();
            return;
        };
        let (id, question) = (self.one.id, self.one.names.question);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor().timer(Duration::from_millis(150)).await;
            let call = this.update(cx, |this, cx| {
                (this.one.id == id && this.one.names.question == question).then(|| {
                    let files = this.one.listed.files.iter().map(|f| (f.index, f.path.clone()));
                    let ending = this.ending(cx);
                    this.model.read(cx).backend().already_there(folder, files.collect(), ending)
                })
            });
            let Ok(Some(call)) = call else { return };
            let there = call.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                if this.one.id == id && this.one.names.question == question {
                    this.one.names.there = there.into_iter().collect();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The size of file `index` in the folder it goes to, when it is there already and ticked.
    pub(super) fn size_there(&self, index: u32) -> Option<u64> {
        self.one.names.there.get(&index).copied().filter(|_| self.one.sel.contains(&index))
    }

    /// At the end of a file's line: a file of its name is there already.
    pub(super) fn there_tag(&self, index: u32, length: u64, p: &Palette) -> Option<AnyElement> {
        let same = self.size_there(index)? == length;
        let (text, why) = if same {
            (
                L("already there", "уже на месте"),
                L(
                    "The folder has a file with this name and size. It is checked first: matching parts are kept, the rest is downloaded over it.",
                    "В папке уже есть файл с таким именем и размером. Сначала он проверяется: совпавшие части остаются, остальное скачивается поверх.",
                ),
            )
        } else {
            (
                L("there, size differs", "есть, другой размер"),
                L(
                    "The folder has a file with this name but another size. The download will overwrite it. To keep it, rename the file here or choose another folder.",
                    "В папке есть файл с таким именем, но другого размера. Загрузка его перезапишет. Чтобы сохранить его, переименуйте файл здесь или выберите другую папку.",
                ),
            )
        };
        Some(
            div()
                .id(SharedString::from(format!("g-there-{index}")))
                .debug_selector(move || format!("g-there-{index}"))
                .flex_shrink_0()
                .text_size(theme::fs(11.))
                .whitespace_nowrap()
                .text_color(if same { p.text_3 } else { p.amber })
                .child(text)
                .tooltip(tip(why))
                .into_any_element(),
        )
    }

    /// Beside «Скачать», in sight whatever the list shows: that a name has to be put right first,
    /// or how many of the ticked files are there already.
    pub(super) fn names_line(&self, p: &Palette) -> Option<Div> {
        let line = |text: String| {
            div().text_size(theme::fs(12.)).line_height(theme::fs(16.)).child(text)
        };
        if self.one.names.refused() {
            let text = L("Fix the name marked in red first", "Сначала исправьте имя, отмеченное красным");
            return Some(line(text.to_owned()).text_color(p.red));
        }
        let (mut there, mut other) = (0u64, 0u64);
        for f in self.one.listed.files.iter().filter(|_| !self.one.names.there.is_empty()) {
            if let Some(size) = self.size_there(f.index) {
                there += 1;
                other += u64::from(size != f.length);
            }
        }
        if there == 0 {
            return None;
        }
        let files = count(there, ["file is", "files are"], ["файл", "файла", "файлов"]);
        let text = match other {
            0 => Lf!(
                "{files} already there and will be checked",
                "{files} уже на\u{a0}месте, проверим {ru_them}",
                ru_them = plural(there, ["", ""], ["его", "их", "их"]),
            ),
            n => Lf!(
                "{files} already there, {n} will be overwritten",
                "{files} уже на\u{a0}месте, {n} {ru_will}",
                ru_will = plural(n, ["", ""], ["будет перезаписан", "будут перезаписаны", "будут перезаписаны"]),
            ),
        };
        Some(
            line(text)
                .debug_selector(|| "g-there".into())
                .text_color(if other > 0 { p.amber } else { p.text_3 }),
        )
    }

    /// The folder the files go to: the one chosen, or the torrent's own in it.
    pub(super) fn goes_to(&self, cx: &Context<Self>) -> std::path::PathBuf {
        let base = std::path::PathBuf::from(self.folder_for(&self.one, cx));
        match self.folder_name().or_else(|| self.own_default()) {
            Some(name) => base.join(name),
            None => base,
        }
    }
}

/// The path of a folder's line.
pub(super) fn folder_path(node: &Node) -> Vec<String> {
    node.path().unwrap_or_default()
}

/// A long name for a menu's line: its beginning and its end.
fn shortened(name: &str) -> String {
    let chars: Vec<char> = name.chars().collect();
    if chars.len() <= 48 {
        return name.to_owned();
    }
    let (begin, end) = (&chars[..32], &chars[chars.len() - 14..]);
    begin.iter().chain(&['…']).chain(end).collect()
}

fn back_words(own: &str) -> String {
    Lf!("Put back “{own}”", "Вернуть «{own}»")
}
