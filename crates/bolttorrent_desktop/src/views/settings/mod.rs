//! Settings in the «Группы» look (round 11): a dialog over nearly the whole window (`card_size`,
//! round 25), with the sections down the left (232 px: «Настройки», the search, the groups of
//! sections, «Клавиши» pinned at the bottom) and the open one on the right (a 64 px header with
//! its name and what it holds, then its groups of rows, all of them open). With room enough a
//! column stands beside the page and does not scroll with it (`aside`): the table of contents
//! «На этой странице» (`toc`, round 26), on Appearance the preview. The open section is
//! `AppModel::settings_section`; `open_settings(true, Some(section), cx)` opens it at one.
//! Language and theme are `AppModel::set_lang` / `set_theme` (saved in window.json, applied at
//! once); the rest goes to the engine (`set_limits`, `set_engine_options`, …) or to the app's
//! settings (`set_app_settings`), the moment it changes, and the toast «Сохранено: … ·
//! Отменить» at the bottom can take it back for 6 s (`saved`).
//!
//! The search finds rows, the best first, and shows them live under the crumb of their section
//! (`found`; what answers what: `ask`, `sayings`). How to build a page: the documentation of `ui`.
//!
//! One module per page or part of one: `general` (General), `appearance`, `layout`,
//! `downloads` (+ `disk`, `watch_opts`, and the categories and watch folders in `privacy`),
//! `speed`, `connections` (+ `limits`, `peerlist`), `network` (+ `netx`, `i2p`), `privacy`,
//! `search`, `search_plugins`, `alerts` (Notifications, RSS), `access` (+ `webui`), `advanced`
//! (+ `behaviour`); the real defaults are in `defaults`; the pieces they share are in `ui`.
//!
//! What the pages stand in: `sections` (names, words, groups, which page a section is), `form` (a record of
//! settings read, shown, saved and taken back: the Web UI, the network extras, I2P), `frame` (the card,
//! the menu, the header, the table of contents, the toast), `fields` (the text boxes and what may be typed
//! into them), `saving` (how a change is saved and taken back), `changed` («Изменено вами»). Here are the
//! view's state, its small actions and `render`, which puts one of the pages into the frame.

mod access;
mod advanced;
mod advice;
mod alerts;
mod appearance;
mod ask;
mod behaviour;
mod category_rules;
mod connections;
mod defaults;
mod disk;
mod downloads;
mod form;
pub(in crate::views) mod found;
mod general;
pub(in crate::views) mod help;
mod layout;
mod limits;
mod network;
mod netx;
mod i2p;
mod peerlist;
mod places;
mod preview;
mod privacy;
mod qb_import;
mod read_cache;
mod reach;
mod rotation;
mod sayings;
mod search;
mod search_plugins;
mod speed;
pub mod updates;
pub(in crate::views) mod ui;
mod watch_opts;
mod webui;
/// Every saver of this card: quick changes keep each other, «Сохранено» only after the engine
/// said yes, «Отменить» puts back what was there.
#[cfg(test)]
mod savers_test;
mod sections;
mod fields;
mod saving;
mod changed;
mod frame;

use crate::theme::{KeyStop as _, Words as _};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
    time::{Duration, Instant},
};

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    Animation, AnimationExt as _, AnyElement, AnyWindowHandle, AppContext as _, AsyncApp, Bounds,
    ClickEvent, Context, Div, Entity, FocusHandle, Focusable as _, FontWeight, InteractiveElement as
    _, IntoElement, KeyDownEvent, MouseButton, ParentElement as _, PathPromptOptions, Pixels,
    Render, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    WeakEntity, Window, canvas, div, point, prelude::FluentBuilder as _, px,
};
use serde::{Serialize, de::DeserializeOwned};

use ask::Ask;

use crate::format::grouped as fmt_num;
use crate::{
    api::{
        AdapterInfo, AppSettings, Associations, EngineOptions, EngineSettings, Indexer, Snapshot,
    },
    i18n::{L, Lf, Lang, lang},
    model::{AppModel, Lane, Saving, SettingsSection, ToastAction, ToastTone},
    motion,
    prefs::Look,
    tabs::TabId,
    theme::{self, Palette, size as sz},
    views::{
        dialogs::{
            At, dialog_top, DialogFocus, Menus, Shown, card_at, close_button,
            icon_button, inert_cover, press_shade, scroll_thumb, smoke_still, tip,
        },
        smoke,
    },
};

use sections::{
    group_of, menu_order, moved_to, nav_groups, row_search, section_desc, section_often,
    section_score,
};
pub(crate) use sections::section_svg;
pub(in crate::views) use fields::{Key, Num};
use fields::{Field, air_port, comes_to, dht_nodes, is_http_url};
use saving::{SaveFolder, Saved, Turns, Undo, carry};
pub(in crate::views) use saving::newest;
use changed::Bulk;
use frame::{card_size, toc_width, TOP_LIFT};

/// Something read from the engine when its section opens.
enum Load<T> {
    Loading,
    Failed,
    Ready(T),
}

/// One indexer being edited: the tick and its three boxes.
struct IdxRow {
    enabled: bool,
    name: Entity<InputState>,
    url: Entity<InputState>,
    key: Entity<InputState>,
}

/// «Часто нужно» of a section: the rows people come for most, as (row id, link text).
/// The rows «Часто нужно» links to on page `s` (the headless test opens each page and looks
/// for them).
#[cfg(test)]
pub(crate) fn often_ids(s: SettingsSection, air: bool, look: Look) -> Vec<&'static str> {
    section_often(s, air, look).into_iter().map(|(id, _)| id).collect()
}

/// Each row that people call something else (`sayings`), with the first of those words.
#[cfg(test)]
pub(crate) fn said_rows() -> impl Iterator<Item = (&'static str, &'static str)> {
    sayings::ids().map(|id| (id, sayings::of(id).split('|').next().unwrap_or_default()))
}

/// The rows of every page that say a word starting with `q`, by id.
#[cfg(test)]
pub(crate) fn rows_saying(
    view: &mut SettingsView,
    q: &str,
    window: &mut Window,
    cx: &mut Context<SettingsView>,
) -> Vec<String> {
    let (Some(app), Some(snap)) = (view.app(cx), view.model.read(cx).snap.clone()) else {
        return Vec::new();
    };
    view.load_for_search(cx);
    let p = theme::colors(cx);
    let mut out = Vec::new();
    for s in menu_order().filter(|s| row_search(*s)) {
        ui::search_begin();
        let _ = view.page(s, &app, &snap, &p, window, cx);
        out.extend(ui::search_end().iter().flat_map(|f| f.saying(q)));
        assert!(!section_desc(s).to_lowercase().contains(q), "{s:?}: the line under its name");
    }
    out
}

pub use access::{KeyLine, key_groups, tab_keys};
pub use found::find_pages;

/// The width of the menu of sections, and the room at either side of a page beside it.
const NAV_W: f32 = 232.;
const BODY_X: f32 = 28.;

pub struct SettingsView {
    model: Entity<AppModel>,
    focus: DialogFocus,
    presence: Shown<()>,
    search: Option<Entity<InputState>>,
    search_query: String,
    _search_sub: Option<Subscription>,
    fields: HashMap<Key, Field>,
    subs: Vec<Subscription>,
    menus: Menus,
    scroll: ScrollHandle,
    /// The list of sections down the left: it scrolls when the window is too short for it.
    nav_scroll: ScrollHandle,
    /// The section drawn last while open: entering another one loads what it needs.
    shown: Option<SettingsSection>,
    /// Bumped on every entry, so an answer for a section left meanwhile is dropped.
    load_gen: u64,
    adapters: Option<Vec<AdapterInfo>>,
    assoc: Option<Load<Associations>>,
    idx: Option<Load<Vec<IdxRow>>>,
    idx_saved: Vec<Indexer>,
    idx_reveal: Vec<usize>,
    /// (row, which box: false name, true address) → what is wrong.
    idx_errors: HashMap<(usize, bool), String>,
    idx_busy: bool,
    idx_subs: Vec<Subscription>,
    /// The folder of the category being added.
    cat_folder: Option<String>,
    /// The category being renamed, and what is wrong with the name typed.
    cat_rename: Option<(String, Option<String>)>,
    cat_error: Option<String>,
    /// «Оформление»: the open font list, the search and colour boxes.
    look_page: appearance::Page,
    /// «Раскладка»: where a line dragged by its grip would land (list, line, after it).
    row_drop: Option<(&'static str, usize, bool)>,
    /// The regular network's extras (Network and Privacy).
    net: netx::NetPage,
    web: webui::WebPage,
    /// «Загрузки»: the box of excluded file names.
    dl_page: downloads::Page,
    /// «Загрузки»: the category whose options are open.
    cat_page: category_rules::Page,
    /// «Загрузки»: what qBittorrent on this computer has to bring over.
    qb: qb_import::Page,
    /// «Уведомления» and «RSS».
    alerts: alerts::AlertsPage,
    /// «Поиск»: search plugins, Python and the search tabs.
    plug: search_plugins::Page,
    /// I2P (Network).
    i2p: i2p::I2pPage,
    /// What the disk says of the folders and programs named on the pages.
    places: places::Places,
    /// Last section change was keyboard Up/Down.
    nav_kbd: bool,
    /// The search that led to the open section (a result, a section of the menu or Enter
    /// pressed during a search): its words are marked there.
    find_ask: Rc<Ask>,
    /// While searching: what it was read as, and the pages found with their best row, the best
    /// first (Enter opens it).
    found: found::Answer,
    /// The row to bring into sight once the page it is on is open.
    jump_next: Option<SharedString>,
    /// The change saved last, for the toast «Сохранено · Отменить» (`saved`).
    saved: Option<Saved>,
    saved_gen: u64,
    /// «Отменить» is putting a change back: that save shows no toast of its own.
    undoing: bool,
    /// The titles of the number boxes drawn by `num_row`: the toast names the box that was
    /// left.
    titles: HashMap<Key, SharedString>,
    /// «Справка рядом»: the row whose «?» card is open, the one drawn last (it fades out from
    /// there), the press beside the card that closed it (the same press on its «?» must not
    /// open it again) and the focus handles of the «?».
    help_open: Option<SharedString>,
    help_last: Option<SharedString>,
    help_closed_at: Option<(SharedString, gpui_kit::Point<Pixels>)>,
    help_focus: Rc<RefCell<ui::FocusPool>>,
    /// «Часто нужно»: the row to bring into view (and how many frames it was looked for),
    /// where it was laid out last, and the row lit after the jump.
    jump: Option<(SharedString, u8)>,
    jump_at: Rc<Cell<Option<Bounds<Pixels>>>>,
    flash: Option<(SharedString, Instant)>,
    /// «Изменено вами» is open instead of a section.
    changed_view: bool,
    /// How many rows differ from their defaults: (count, `saved_gen` then, when counted).
    changed_count: Option<(usize, u64, Instant)>,
    /// When Settings was opened: the pages load what they show a moment later.
    opened_at: Instant,
    /// Those rows, by id in the order of the menu, with what puts each back: as the last
    /// frame found them (pages are built only while a frame is drawn).
    changed_resets: Vec<(SharedString, ui::Reset)>,
    /// «Вернуть всё», or taking it back, under way.
    bulk: Option<Bulk>,
    /// The window the card is in (the steps of «Вернуть всё» need it).
    window_handle: Option<AnyWindowHandle>,
    /// The width of the column beside the open page (Appearance's preview), when it has one.
    aside: Option<f32>,
    /// The parts of the page as it was drawn last, and the top of it then: the table of contents
    /// beside it lights the one being read.
    parts: Vec<ui::Part>,
    page_top: ui::Spot,
    /// The part a press in the table of contents went to, and where the page stood then: it is
    /// the one being read until the page moves (the last ones cannot come to the top).
    part_held: Option<(usize, Pixels)>,
    /// `--settings-show tall`: the card as high as the window, for a picture of a whole page.
    tall: bool,
    /// `AppModel::imported` as this page last saw it.
    imported: u64,
}

impl SettingsView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            focus: DialogFocus::new(cx),
            presence: Shown::default(),
            search: None,
            search_query: String::new(),
            _search_sub: None,
            fields: HashMap::new(),
            subs: Vec::new(),
            menus: Menus::default(),
            scroll: ScrollHandle::new(),
            nav_scroll: ScrollHandle::new(),
            shown: None,
            load_gen: 0,
            adapters: None,
            assoc: None,
            idx: None,
            idx_saved: Vec::new(),
            idx_reveal: Vec::new(),
            idx_errors: HashMap::new(),
            idx_busy: false,
            idx_subs: Vec::new(),
            cat_folder: None,
            cat_rename: None,
            cat_error: None,
            look_page: appearance::Page::default(),
            row_drop: None,
            net: netx::NetPage::default(),
            web: webui::WebPage::default(),
            dl_page: downloads::Page::default(),
            cat_page: category_rules::Page::default(),
            qb: qb_import::Page::default(),
            alerts: alerts::AlertsPage::default(),
            plug: search_plugins::Page::default(),
            i2p: i2p::I2pPage::default(),
            places: Default::default(),
            nav_kbd: false,
            find_ask: Rc::default(),
            found: Default::default(),
            jump_next: None,
            saved: None,
            saved_gen: 0,
            undoing: false,
            titles: HashMap::new(),
            help_open: None,
            help_last: None,
            help_closed_at: None,
            help_focus: Rc::default(),
            jump: None,
            jump_at: Rc::default(),
            flash: None,
            changed_view: false,
            changed_count: None,
            opened_at: Instant::now(),
            changed_resets: Vec::new(),
            bulk: None,
            window_handle: None,
            parts: Vec::new(),
            page_top: Rc::default(),
            part_held: None,
            aside: None,
            tall: false,
            imported: 0,
        }
    }

    fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.menus.close() {
            cx.notify();
            return;
        }
        self.help_open = None;
        self.model
            .update(cx, |m, cx| m.open_settings(false, None, cx));
    }

    /// Opens a section; the focus goes to the card, so ↑ ↓ keep moving through the list.
    fn go(&mut self, s: SettingsSection, window: &mut Window, cx: &mut Context<Self>) {
        window.focus(&self.focus.handle, cx);
        self.leave_changed_view();
        self.model
            .update(cx, |m, cx| m.open_settings(true, Some(s), cx));
        cx.notify();
    }

    // ---- «Справка рядом» -------------------------------------------------------------------

    /// A press on a row's «?»: its card opens, or closes when it was open. The press that went
    /// down beside the open card (and closed it) does not open it again.
    fn toggle_help(&mut self, e: &ui::HelpPress, cx: &mut Context<Self>) {
        let closed_now = e
            .at
            .is_some_and(|at| self.help_closed_at.as_ref() == Some(&(e.id.clone(), at)));
        self.help_closed_at = None;
        if closed_now {
            return;
        }
        self.help_open = if self.help_open.as_ref() == Some(&e.id) {
            None
        } else {
            Some(e.id.clone())
        };
        cx.notify();
    }

    /// A press beside the open card closes it.
    fn help_outside(&mut self, e: &ui::HelpPress, cx: &mut Context<Self>) {
        if self.help_open.as_ref() == Some(&e.id) {
            self.help_open = None;
            self.help_closed_at = e.at.map(|at| (e.id.clone(), at));
            cx.notify();
        }
    }

    /// Whether the pages speak of Air at all (`AppModel::air_on`).
    fn air_on(&self, cx: &Context<Self>) -> bool {
        self.model.read(cx).air_on()
    }

    /// The engine's settings with the changes still on their way to it.
    fn engine(&self, cx: &Context<Self>) -> Option<EngineSettings> {
        self.model.read(cx).engine_now()
    }

    fn app(&self, cx: &Context<Self>) -> Option<AppSettings> {
        self.model.read(cx).app.clone()
    }

    /// Asks for a folder (`folder`) or a file, then hands the path on.
    fn pick_path(
        &mut self,
        folder: bool,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, String, &mut Context<Self>) + 'static,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: !folder,
            directories: folder,
            multiple: false,
            prompt: None,
        });
        let model = self.model.clone();
        // The row that asked: the change made after the picker is named after it.
        let asker = ui::touched();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let picked = match rx.await {
                Ok(Ok(Some(paths))) => paths.into_iter().next(),
                Ok(Err(e)) => {
                    let what = if folder {
                        L(
                            "Couldn't open the folder picker",
                            "Не удалось открыть выбор папки",
                        )
                    } else {
                        L(
                            "Couldn't open the file picker",
                            "Не удалось открыть выбор файла",
                        )
                    };
                    model.update(cx, |m, cx| m.failed(what, &e, cx));
                    None
                }
                _ => None,
            };
            let Some(path) = picked else { return };
            let path = path.to_string_lossy().into_owned();
            let _ = this.update(cx, |this, cx| {
                if let Some(t) = asker {
                    ui::touch(t);
                }
                then(this, path, cx)
            });
        })
        .detach();
    }

    /// What a page shows when its settings couldn't be read: the line and «Try again».
    fn read_failed(
        &self,
        id: &'static str,
        what: &str,
        p: &Palette,
        cx: &mut Context<Self>,
        again: fn(&mut Self, &mut Context<Self>),
    ) -> Div {
        ui::empty(theme::glyph::WARNING, what.to_owned(), p).child(
            crate::views::dialogs::btn(
                id,
                crate::views::dialogs::Btn::Ghost,
                crate::views::dialogs::Size::Sm,
                Some(theme::glyph::REFRESH),
                L("Try again", "Повторить"),
                false,
                p,
            )
            .on_click(cx.listener(move |this, _, _, cx| again(this, cx))),
        )
    }

    fn toast_info(&mut self, text: &str, cx: &mut Context<Self>) {
        let text = text.to_owned();
        self.model
            .update(cx, |m, cx| m.say(text, ToastTone::Info, cx));
    }

    // ---- drawing ---------------------------------------------------------------------------

    /// Opens section `s` from the search: the search box is emptied, the section shows its rows
    /// with the words marked and brings the best of them into view.
    fn open_found(&mut self, s: SettingsSection, window: &mut Window, cx: &mut Context<Self>) {
        self.find_ask = self.found.ask.clone();
        self.jump_next = self.found.pages.iter().find(|(x, _)| *x == s).and_then(|(_, row)| row.clone());
        self.search_query.clear();
        if let Some(st) = self.search.clone() {
            st.update(cx, |st, cx| st.set_value("", window, cx));
        }
        self.nav_kbd = true;
        self.go(s, window, cx);
        cx.notify();
    }

    /// A button's way to a row of another page (or of this one).
    pub(super) fn lead_to(
        &mut self,
        s: SettingsSection,
        id: &'static str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.jump_next = Some(id.into());
        self.help_open = None;
        self.leave_changed_view();
        self.go(s, window, cx);
        cx.notify();
    }

    /// Puts `text` on the clipboard and says so.
    pub(super) fn copy(&mut self, text: &str, cx: &mut Context<Self>) {
        cx.write_to_clipboard(gpui_kit::ClipboardItem::new_string(text.to_owned()));
        let said = Lf!("Copied: {text}", "Скопировано: {text}");
        self.toast_info(&said, cx);
    }

    /// Puts `word` into the search, as if it had been typed.
    fn search_for(&mut self, word: &str, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(st) = self.search.clone() {
            st.update(cx, |st, cx| st.set_value(word.to_owned(), window, cx));
        }
        self.search_query = word.to_owned();
        self.scroll.set_offset(point(px(0.), px(0.)));
        cx.notify();
    }

    /// Scrolls the page so that `hit` (laid out at the current offset) is in view, a little
    /// below the top; one already in view stays where it is.
    fn bring_into_view(&mut self, hit: gpui_kit::Bounds<gpui_kit::Pixels>) {
        let view = self.scroll.bounds();
        if view.size.height <= px(0.) {
            return;
        }
        let top = view.origin.y + px(8.);
        let bottom = view.origin.y + view.size.height - px(8.);
        if hit.origin.y >= top && hit.origin.y + hit.size.height <= bottom {
            return;
        }
        let off = self.scroll.offset();
        let max = self.scroll.max_offset().y.max(px(0.));
        // Where the hit is in the page, from the page's top.
        let at = hit.origin.y - view.origin.y - off.y;
        let y = (at - px(56.)).max(px(0.)).min(max);
        self.scroll.set_offset(point(px(0.), -y));
    }

    /// Empties the search and leaves the caret in it, for the next try.
    fn clear_search(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.search_query.clear();
        self.find_ask = Rc::default();
        self.scroll.set_offset(point(px(0.), px(0.)));
        if let Some(s) = self.search.clone() {
            s.update(cx, |st, cx| st.set_value("", window, cx));
            let f = s.read(cx).focus_handle(cx);
            window.focus(&f, cx);
        }
        cx.notify();
    }

    // ---- rows of the «Группы» pages ------------------------------------------------------

    /// The one folder control as a row (`ui::folder_control`): the folder in a field
    /// («Не выбрана» when there is none), «Обзор…» and, when `off` says what no folder means,
    /// × to clear it. `save` gets the folder picked, or None when it is cleared. The hint is
    /// `on` while there is a folder, else `off`. A folder that may be empty has empty as its
    /// default: such a row shows the changed mark while one is set, and «Вернуть как было»
    /// clears it.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn folder_row(
        &mut self,
        id: &'static str,
        title: &str,
        now: Option<String>,
        on: &str,
        off: Option<&str>,
        save: SaveFolder,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let pick = save.clone();
        let browse: ui::OnClick = Box::new(cx.listener(move |this, _, _, cx| {
            let pick = pick.clone();
            this.pick_path(true, cx, move |this, f, cx| pick(this, Some(f), cx));
        }));
        let clear = off.map(|_| {
            let save = save.clone();
            Box::new(cx.listener(move |this, _, _, cx| save(this, None, cx))) as ui::OnClick
        });
        let hint = match (&now, off) {
            (None, Some(off)) => off,
            _ => on,
        };
        let set = now.is_some();
        let away = now.as_deref().and_then(|f| self.drive_away(f, cx));
        let row = ui::Row::new(id, title.to_owned())
            .hint(hint.to_owned())
            .warn(away)
            .control(ui::folder_control(id, now.as_deref(), browse, clear, p));
        if off.is_some() {
            row.changed(set, cx.listener(move |this, _, _, cx| save(this, None, cx)))
        } else {
            row
        }
    }
}

impl Render for SettingsView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let _prof = crate::prof::probe("settings");
        let p = theme::colors(cx);
        let (open, section, app, snap) = {
            let m = self.model.read(cx);
            (
                m.settings_open,
                m.settings_section,
                m.app.clone(),
                m.snap.clone(),
            )
        };
        let ready = open && app.is_some() && snap.is_some();
        self.focus.sync(ready, window, cx);
        // On its way out the page stays as it was: the search box and the section are cleared
        // once it has gone.
        let Some(at) = self.presence.tick_open(ready, window, cx) else {
            if self.shown.take().is_some() {
                self.menus.close();
                self.search_query.clear();
                self.find_ask = Rc::default();
                self.jump_next = None;
                self.nav_kbd = false;
                self.saved = None;
                self.look_page.forget();
                self.parts.clear();
                self.part_held = None;
                self.help_open = None;
                self.help_last = None;
                self.jump = None;
                self.flash = None;
                self.changed_view = false;
                self.changed_count = None;
                self.finish_reset_closed(window, cx);
                cx.defer_in(window, |this, _, cx| this.tell_refused(cx));
                if let Some(s) = &self.search {
                    s.update(cx, |st, cx| st.set_value("", window, cx));
                }
            }
            return div().into_any_element();
        };
        self.window_handle = Some(window.window_handle());
        // Settings came from a file: every page reads its own again, as on opening, and a change
        // made before is not offered to be taken back.
        let imported = self.model.read(cx).imported;
        if ready && std::mem::replace(&mut self.imported, imported) != imported {
            self.shown = None;
            self.saved = None;
            self.changed_count = None;
            self.load_net_extras(cx);
            self.load_i2p(cx);
            self.load_webui(cx);
        }
        if !ready {
            self.menus.close();
        } else if self.shown != Some(section) {
            if self.shown.is_none() {
                // Settings just opened: the pages that load what they show load it now, so
                // «Изменено вами» counts their rows too.
                self.opened_at = Instant::now();
                cx.defer_in(window, |this, _, cx| this.load_for_search(cx));
            } else {
                self.leave_changed_view();
            }
            self.help_open = None;
            self.jump = None;
            self.flash = None;
            // A new page appears at once: no fade between pages.
            self.shown = Some(section);
            self.nav_kbd = false;
            self.menus.close();
            self.scroll.set_offset(point(px(0.), px(0.)));
            self.part_held = None;
            // A section opened again starts from the saved values (React mounts it anew): a
            // box left with a refused value and its error shows the saved value again. Such a
            // box waits for `tell_refused`: this frame may build its page too (the count of
            // «Изменено вами»), and the error would go before it is told.
            for f in self.fields.values_mut().filter(|f| f.error.is_none()) {
                f.synced = None;
            }
            cx.defer_in(window, |this, _, cx| this.tell_refused(cx));
            self.net.forget();
            self.web.forget();
            self.i2p.forget();
            self.alerts.forget();
            self.plug.forget();
            self.dl_page.forget();
            self.look_page.forget();
            cx.defer_in(window, move |this, window, cx| {
                this.enter(section, window, cx)
            });
        }
        // `--settings-show` (for pictures): «Изменено вами», a row's «?» card (the row brought
        // into sight first), a «Часто нужно» jump, or the whole page at once. Taken once.
        if ready && let Some(show) = self.model.update(cx, |m, _| m.settings_start.take()) {
            if show == "changed" {
                cx.defer_in(window, |this, window, cx| this.open_changed_view(window, cx));
            } else if let Some(id) = show.strip_prefix("help:") {
                let id = SharedString::from(id.to_owned());
                self.jump = Some((id.clone(), 0));
                self.help_open = Some(id);
            } else if let Some(id) = show.strip_prefix("jump:") {
                let id = SharedString::from(id.to_owned());
                match moved_to(&id).filter(|s| *s != section) {
                    Some(s) => cx.defer_in(window, move |this, window, cx| {
                        this.jump_next = Some(id);
                        this.go(s, window, cx);
                    }),
                    None => self.jump = Some((id, 0)),
                }
            } else if let Some(name) = show.strip_prefix("cat:") {
                // A category's options, open under its row (Classic's sidebar, pictures), from
                // their first row or, after "@", the one named (`cat:Video@set-catrule-files-row`).
                let (name, row) = name.split_once('@').unwrap_or((name, "set-catrule-part-row"));
                self.cat_page.open = Some(name.to_owned());
                self.jump = Some((SharedString::from(row.to_owned()), 0));
            } else {
                self.tall = true;
            }
        }
        let (Some(app), Some(snap)) = (app, snap) else {
            return div().into_any_element();
        };

        // What stands beside the page: Appearance's preview, else the page's table of contents.
        let q = self.search_query.trim().to_lowercase();
        let vp = crate::chrome::room(window);
        let page_w = card_size(vp.width.as_f32(), vp.height.as_f32(), self.tall).0
            - 2.
            - NAV_W
            - 2. * BODY_X;
        let looks = section == SettingsSection::Appearance && q.is_empty() && !self.changed_view;
        self.aside = looks.then(|| appearance::aside_width(page_w)).flatten();
        let toc = if looks { None } else { toc_width(page_w) };

        // «Справка рядом»: which card is out, and what the «?» of the rows do.
        let help_open = self.help_open.clone();
        if help_open.is_some() {
            self.help_last = help_open.clone();
        }
        let help_v = motion::presence(
            window,
            cx,
            "set-help-pop",
            help_open.is_some(),
            motion::POP_IN,
            motion::POP_OUT,
        );
        self.help_focus
            .borrow_mut()
            .top_up(24, || cx.focus_handle().tab_stop(true));
        ui::help_begin(Some(ui::HelpCtx {
            shown: help_v.and_then(|v| self.help_last.clone().map(|id| (id, v))),
            leaving: help_open.is_none(),
            toggle: Rc::new(cx.listener(|this, e: &ui::HelpPress, _, cx| this.toggle_help(e, cx))),
            outside: Rc::new(
                cx.listener(|this, e: &ui::HelpPress, _, cx| this.help_outside(e, cx)),
            ),
            focus: self.help_focus.clone(),
        }));
        // The row a «Часто нужно» link brought into view: lit at once, fading after a beat.
        let lit = self.flash.as_ref().and_then(|(id, t)| {
            let (hold, fade) = (0.25, 0.65);
            let el = t.elapsed().as_secs_f32();
            if el >= hold + fade {
                return None;
            }
            window.request_animation_frame();
            let v = if el < hold || motion::reduced() {
                1.
            } else {
                1. - motion::ease_out((el - hold) / fade)
            };
            Some((id.clone(), v))
        });
        if lit.is_none() {
            self.flash = None;
        }
        ui::flash(lit);

        // How many rows differ from their defaults (the menu shows it): counted again after a
        // change, else every few seconds (the engine's settings may change from elsewhere).
        let mut changed_list = None;
        // Just opened, the rows of the pages still loading come one after another.
        let soon = self.opened_at.elapsed() < Duration::from_secs(4);
        let every = Duration::from_millis(if soon { 400 } else { 3000 });
        if self.changed_view || self.bulk.is_some() {
            let list = self.changed_rows(&app, &snap, &p, window, cx);
            let n = list.iter().map(|(_, r)| r.len()).sum();
            self.changed_count = Some((n, self.saved_gen, Instant::now()));
            self.keep_changed(&list);
            changed_list = Some(list);
        } else if self.changed_count.as_ref().is_none_or(|(_, g, t)| {
            *g != self.saved_gen || t.elapsed() > every
        }) {
            let list = self.changed_rows(&app, &snap, &p, window, cx);
            let n = list.iter().map(|(_, r)| r.len()).sum();
            self.changed_count = Some((n, self.saved_gen, Instant::now()));
            self.keep_changed(&list);
        }
        let changed_n = self.changed_count.as_ref().map_or(0, |(n, _, _)| *n);

        if !q.is_empty() {
            // A search: the rows that answer it, from every page.
            let results = self.search_all(&q, &app, &snap, &p, window, cx);
            let desc = results.words();
            let hits: Vec<(SettingsSection, usize)> = results.counts();
            ui::parts_begin();
            let body = self.results(&q, results, &p, cx);
            let aside = self.toc(toc, &p, cx);
            // A section found by its name (no rows) shows no number but is not dimmed.
            let nav = self.nav(section, Some(&hits), changed_n, &p, window, cx);
            return self.frame(
                None,
                L("Search", "Поиск").into(),
                desc.into(),
                nav,
                body,
                aside,
                at,
                &p,
                window,
                cx,
            );
        }
        self.found = Default::default();

        if self.changed_view {
            let list = changed_list.unwrap_or_default();
            let n: usize = list.iter().map(|(_, r)| r.len()).sum();
            let desc = if n == 0 {
                L("Everything is as installed", "Всё как после установки").to_owned()
            } else {
                Lf!(
                    "{settings} not as installed",
                    "{settings} не как после установки",
                    settings = crate::i18n::count(
                        n as u64,
                        ["setting", "settings"],
                        ["настройка", "настройки", "настроек"],
                    ),
                )
            };
            ui::parts_begin();
            let body = self.changed_body(list, &p, cx);
            let aside = self.toc(toc, &p, cx);
            let nav = self.nav(section, None, changed_n, &p, window, cx);
            return self.frame(
                Some("undo-2"),
                L("Changed by you", "Изменено вами").into(),
                desc.into(),
                nav,
                body,
                aside,
                at,
                &p,
                window,
                cx,
            );
        }

        if let Some(id) = self.jump_next.take() {
            self.jump = Some((id, 0));
            self.jump_at.set(None);
        }
        // The row a link or the search asked for, laid out in the last frame, comes into view
        // and is lit; a row the page does not draw now is given up after a few frames.
        // While the page waits for the engine, the rows above may still come and push it down:
        // the jump waits with it.
        let settled = self.settled(section);
        let mut jumping = None;
        if !settled {
            jumping = self.jump.take();
        } else if let Some((id, tries)) = self.jump.take() {
            match self.jump_at.take() {
                Some(hit) => {
                    self.bring_into_view(hit);
                    self.flash = Some((id, Instant::now()));
                    window.request_animation_frame();
                }
                None if tries < 3 => jumping = Some((id, tries + 1)),
                None => {}
            }
        }
        ui::page_begin(self.find_ask.clone());
        if let Some((id, _)) = jumping.as_ref().filter(|_| settled) {
            ui::page_jump(id.clone(), self.jump_at.clone());
            window.request_animation_frame();
        }
        self.jump = jumping;
        ui::parts_begin();
        let page = self.page(section, &app, &snap, &p, window, cx);
        ui::page_end();
        // The table of contents names every part of the page; without it, the most needed rows.
        let often = if toc.is_some() { None } else { self.often_line(section, &p, cx) };
        let lift = if often.is_some() { 0. } else { TOP_LIFT };
        let body =
            div().col().children(often).child(div().mt(px(-lift)).child(page));
        let parts = self.toc(toc, &p, cx);
        let aside = match self.aside {
            Some(w) => {
                let h = card_size(vp.width.as_f32(), vp.height.as_f32(), false).1;
                Some((w, self.look_aside(w, h, &p, cx).into_any_element()))
            }
            None => parts,
        };
        let nav = self.nav(section, None, changed_n, &p, window, cx);
        self.frame(
            Some(section_svg(section)),
            section.label().into(),
            section_desc(section).into(),
            nav,
            body,
            aside,
            at,
            &p,
            window,
            cx,
        )
    }
}
