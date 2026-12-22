//! The names of the files and folders in the add dialog's tree (issue #40): renamed there, by the
//! pencil, a right click or F2, before the download starts. The torrent gets them with the add, so
//! its files are looked for and made under these names from the first byte. Intake only: Air seeds
//! the person's own files as they are called.
//!
//! The torrent's own folder is not in the tree: its name is the box «Имя папки» over it
//! (`root.rs`), the only place for it.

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

use super::{GateView, Listed};
use crate::{
    api::{Kind, Preview},
    format::count,
    i18n::{L, Lang, lang, plural},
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
        self.kind == Kind::Intake && self.preview.as_ref().is_some_and(|p| p.already.is_none())
    }

    /// The files of `preview` under the names they have now. For Air they are the torrent's own.
    pub(super) fn list_files(&mut self, preview: &Preview) {
        let names = (self.kind == Kind::Intake).then_some(&self.names);
        self.listed = Rc::new(Listed::of(preview, names));
    }

    /// After a change of names: the tree is put together anew, the folders opened or closed by
    /// hand stay so.
    fn names_changed(&mut self, cx: &mut Context<Self>) {
        self.names.folders = self.names.files.folders();
        self.names.rev += 1;
        let Some(preview) = self.preview.clone() else {
            return;
        };
        // A folder is known by its place among the others, which a name changes: by a file in it
        // and how deep it is, it is found again.
        let before = self.listed.clone();
        let toggled: Vec<(u32, usize)> = self
            .toggled
            .iter()
            .filter_map(|id| {
                let node = before.top.as_ref()?.find(id)?;
                Some((node.first()?.index, node.path()?.len()))
            })
            .collect();
        self.list_files(&preview);
        self.toggled = toggled
            .into_iter()
            .filter_map(|(file, depth)| {
                let path = self.names.path(file)?.get(..depth)?;
                Some(self.listed.top.as_ref()?.at(path)?.id.clone())
            })
            .collect();
        cx.notify();
    }

    /// Turns the name of `path` into a box with it, the name before a file's ending selected.
    fn start_name(&mut self, path: Vec<String>, window: &mut Window, cx: &mut Context<Self>) {
        let name = path.last().cloned().unwrap_or_default();
        self.name_box(path, name, window, cx);
    }

    fn name_box(
        &mut self,
        path: Vec<String>,
        text: String,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // One at a time: a name typed before is taken first, or stays to be put right.
        let open = self.names.editing.as_ref().is_some_and(|e| e.path == path);
        if open || self.busy || !self.can_rename() || !self.take_name(cx) {
            return;
        }
        let folder = (self.listed.top.as_ref()).is_some_and(|top| top.at(&path).is_some());
        if !folder && !self.listed.files.iter().any(|f| f.path == path) {
            // The name just taken was of a folder over it: the line has another path now.
            return;
        }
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
                if let Some(e) = &mut this.names.editing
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
        self.names.editing = Some(Editing {
            path,
            input,
            error: None,
            refused: String::new(),
            _sub: sub,
        });
        self.names.show.set(true);
        cx.notify();
    }

    /// Takes the name in the box, if one is open. False: it cannot be, the box stays and says why.
    pub(super) fn take_name(&mut self, cx: &mut Context<Self>) -> bool {
        let Some(e) = &mut self.names.editing else {
            return true;
        };
        let name = e.input.read(cx).value().to_string();
        let mut path = e.path.clone();
        if path.last() == Some(&name) {
            self.names.editing = None;
            self.names.last = Some(path);
            cx.notify();
            return true;
        }
        if let Err(why) = self.names.files.rename(&path, &name) {
            e.error = Some(engine_text(&format!("{why:#}")));
            e.refused = name;
            self.names.show.set(true);
            cx.notify();
            return false;
        }
        self.names.editing = None;
        if let Some(last) = path.last_mut() {
            *last = name;
        }
        self.names.last = Some(path);
        self.names_changed(cx);
        true
    }

    /// Esc: the name stays as it was before the box.
    fn drop_name(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(e) = self.names.editing.take() {
            self.names.last = Some(e.path);
            self.back_to_line(window, cx);
        }
    }

    /// The keys go on from the line whose name was changed last.
    fn back_to_line(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.names.show.set(true);
        dialogs::focus_later(self.names.focus.clone(), window, cx);
        cx.notify();
    }

    /// The folder at `path` opens or closes: a refused name in it would hold the start back out of
    /// sight, so it goes.
    pub(super) fn leave_names(&mut self, path: &[String]) {
        if self.names.refused() {
            self.names.editing.take_if(|e| e.path != path && e.path.starts_with(path));
        }
    }

    /// Esc in the dialog closes a line's menu first, or a refused name's box the caret has left.
    pub(super) fn close_names(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        if self.names.menu.is_some() {
            self.close_menu(window, cx);
            return true;
        }
        let refused = self.names.refused() && window.last_input_was_keyboard();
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
        let Some(own) = self.names.files.own_name(&path).map(str::to_owned) else {
            return;
        };
        if self.names.files.put_back(&path).is_err() {
            self.name_box(path, own, window, cx);
            self.take_name(cx);
            return;
        }
        let mut path = path;
        if let Some(last) = path.last_mut() {
            *last = own;
        }
        self.names.last = Some(path);
        self.back_to_line(window, cx);
        self.names_changed(cx);
    }

    /// `--rename`: names given, for pictures. "a/b.mkv=c.mkv", several separated by "|"; "?"
    /// before the name leaves it in its box, "!" tries to take it from there.
    pub(super) fn names_for_pictures(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.preview.is_none() || self.model.read(cx).gate_names.is_none() {
            return;
        }
        let given = self.model.update(cx, |m, _| m.gate_names.take()).unwrap_or_default();
        for (at, name) in given.split('|').filter_map(|one| one.split_once('=')) {
            let path: Vec<String> = at.split('/').map(str::to_owned).collect();
            let typed = name.strip_prefix(['?', '!']);
            self.name_box(path, typed.unwrap_or(name).to_owned(), window, cx);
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
                this.names.menu = Some(Menu {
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
        let now = self.names.editing.as_ref().map(|e| &e.path).or(self.names.last.as_ref())?;
        if now != path || !self.names.show.get() {
            return None;
        }
        let show = self.names.show.clone();
        let list = self.names.in_a_box.then(|| self.files_scroll.clone());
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
        if self.names.last.as_deref() == Some(path) {
            tick.track_focus(&self.names.focus)
        } else {
            tick
        }
    }

    /// The pencil after a name and, after one that is not the torrent's own, the way back to it.
    /// `file`: the file's index, None for a folder.
    pub(super) fn name_buttons(
        &self,
        path: &[String],
        file: Option<u32>,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Vec<AnyElement> {
        if !self.can_rename() {
            return Vec::new();
        }
        // By the file, or by the folder's path: the line keeps its buttons when others change.
        let key = file.map_or_else(|| path.join("/"), |index| index.to_string());
        let name = path.last().map(String::as_str).unwrap_or_default();
        let (at, back_to) = (path.to_vec(), path.to_vec());
        let pencil: SharedString = format!("g-ren-{key}").into();
        let words = match (lang(), file.is_none()) {
            (Lang::En, true) => format!("Rename the folder “{name}”"),
            (Lang::Ru, true) => format!("Переименовать папку «{name}»"),
            (Lang::En, false) => format!("Rename “{name}”"),
            (Lang::Ru, false) => format!("Переименовать «{name}»"),
        };
        let mut buttons = vec![
            ui::icon_button(pencil.clone(), glyph::RENAME, true, &words, p)
                .debug_selector(move || pencil.to_string())
                .flex_shrink_0()
                .text_color(p.text_3)
                .on_click(cx.listener(move |this, _, window, cx| {
                    // Not the tick of the row it sits in.
                    cx.stop_propagation();
                    this.start_name(at.clone(), window, cx);
                }))
                .into_any_element(),
        ];
        if let Some(own) = self.names.own_name(path, file) {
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
                .tooltip(tip(back_words(own)))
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
        let e = self.names.editing.as_ref().filter(|e| e.path == path)?;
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
        if self.names.menu.take().is_some() {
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
        let menu = self.names.menu.as_ref()?;
        let vp = window.viewport_size();
        let item = |id: &'static str, label: &str| {
            ui::popup_item(id, label, false, true, p).debug_selector(move || id.into())
        };
        let path = menu.path.clone();
        let mut card = ui::popup_card("g-menu", 200., true, p).child(
            item("g-menu-rename", L("Rename…", "Переименовать…")).on_click(cx.listener(
                move |this, _, window, cx| {
                    this.names.menu = None;
                    this.start_name(path.clone(), window, cx);
                },
            )),
        );
        if let Some(own) = self.names.files.own_name(&menu.path) {
            let path = menu.path.clone();
            card = card.child(
                item("g-menu-back", &back_words(&shortened(own))).on_click(
                    cx.listener(move |this, _, window, cx| {
                        this.names.menu = None;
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
    /// is another one than before. A folder's name being typed is waited for.
    pub(super) fn look_there(&mut self, cx: &mut Context<Self>) {
        // On its way out the dialog stays as it was.
        if self.model.read(cx).gate.is_none() {
            return;
        }
        let wanted = self.can_rename() && !self.loading && !self.folder.is_empty();
        let want = (wanted && self.root_problem(cx).is_none())
            .then(|| (self.goes_to(cx).display().to_string(), self.names.rev));
        if want == self.names.asked {
            return;
        }
        self.names.asked = want.clone();
        self.names.question += 1;
        let Some((folder, _)) = want else {
            self.names.there.clear();
            return;
        };
        let question = self.names.question;
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            cx.background_executor().timer(Duration::from_millis(150)).await;
            let call = this.update(cx, |this, cx| {
                (this.names.question == question).then(|| {
                    let files = this.listed.files.iter().map(|f| (f.index, f.path.clone()));
                    let ending = this.ending(cx);
                    this.model.read(cx).backend().already_there(folder, files.collect(), ending)
                })
            });
            let Ok(Some(call)) = call else { return };
            let there = call.await.unwrap_or_default();
            let _ = this.update(cx, |this, cx| {
                if this.names.question == question {
                    this.names.there = there.into_iter().collect();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// The size of file `index` in the folder it goes to, when it is there already and ticked.
    fn size_there(&self, index: u32) -> Option<u64> {
        self.names.there.get(&index).copied().filter(|_| self.sel.contains(&index))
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
        if self.names.refused() {
            let text = L("Fix the name marked in red first", "Сначала исправьте имя, отмеченное красным");
            return Some(line(text.to_owned()).text_color(p.red));
        }
        let (mut there, mut other) = (0u64, 0u64);
        for f in self.listed.files.iter().filter(|_| !self.names.there.is_empty()) {
            if let Some(size) = self.size_there(f.index) {
                there += 1;
                other += u64::from(size != f.length);
            }
        }
        if there == 0 {
            return None;
        }
        let files = count(there, ["file is", "files are"], ["файл", "файла", "файлов"]);
        let text = match (lang(), other) {
            (Lang::En, 0) => format!("{files} already there and will be checked"),
            (Lang::Ru, 0) => {
                let them = plural(there, ["", ""], ["его", "их", "их"]);
                format!("{files} уже на\u{a0}месте, проверим {them}")
            }
            (Lang::En, n) => format!("{files} already there, {n} will be overwritten"),
            (Lang::Ru, n) => {
                let will = plural(n, ["", ""], ["будет перезаписан", "будут перезаписаны", "будут перезаписаны"]);
                format!("{files} уже на\u{a0}месте, {n} {will}")
            }
        };
        Some(
            line(text)
                .debug_selector(|| "g-there".into())
                .text_color(if other > 0 { p.amber } else { p.text_3 }),
        )
    }

    /// The folder the files go to: the one chosen, or the torrent's own in it.
    pub(super) fn goes_to(&self, cx: &App) -> std::path::PathBuf {
        let base = std::path::PathBuf::from(&self.folder);
        match self.folder_name(cx).or_else(|| self.own_default()) {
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
    match lang() {
        Lang::En => format!("Put back “{own}”"),
        Lang::Ru => format!("Вернуть «{own}»"),
    }
}
