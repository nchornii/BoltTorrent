//! The add dialog (components/Gate.tsx): a .torrent, magnet or link → preview → where and what
//! → add, for the tab it was opened on (green Air, blue Intake). Files dropped on the window,
//! Ctrl+O, Ctrl+V with a link and a second launch open it (`AppModel::receive`); closing it
//! opens the next waiting file (`AppModel::open_gate(None)`).

use crate::theme::KeyStop as _;
use std::rc::Rc;

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    AnyElement, App, AppContext as _, AsyncApp, Context, Div, Entity, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, PathPromptOptions,
    Render, ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    Stateful, WeakEntity, Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{AddRequest, Kind, Link, Source},
    format::bytes,
    i18n::{L, Lf, count},
    model::{AppModel, Gate, ToastTone},
    theme::{self, Palette, glyph},
    views::{
        dialogs::{
            self, Btn, DialogFocus, Frame, Menus, Shown, Size, btn, field_err,
            folder_box, glyph_el, note, scroll_thumb, tinted, tip,
        },
        explain::{Explain, Term},
        list::{actions::RenameTorrent, viewport::Lines},
        tree::TreeFile,
    },
};

/// The files: the tree with its ticks, and the box that finds among them.
mod files;
/// qBittorrent's add options of the dialog (layout, stop condition, automatic management…).
pub(super) mod opts;
/// The names of the files and folders in the tree, changed before the start (issue #40).
mod names;
/// One torrent of the dialog: its files, what was chosen of them, the search for them.
mod one;
/// Several at once: the list, and one press for all of them.
mod several;
/// The folder it goes into, and what the disk says of it.
pub(crate) mod folder;
/// The folders it offers: the last ones, the categories' («Недавние папки»).
mod folder_menu;
/// A torrent that is in the list already.
pub(super) mod here;
/// The download's own folder and its name.
mod root;

/// A magnet or an http(s) link to a .torrent, as typed or pasted (`linkSource` of Gate.tsx).
pub fn link_source(s: &str) -> Option<Source> {
    let t = s.trim();
    let lower = t.to_ascii_lowercase();
    if lower.starts_with("magnet:?") {
        return Some(Source::Magnet(t.to_owned()));
    }
    let rest = lower
        .strip_prefix("http://")
        .or_else(|| lower.strip_prefix("https://"));
    match rest {
        Some(r) if !r.is_empty() && !r.contains(char::is_whitespace) => {
            Some(Source::Url(t.to_owned()))
        }
        _ => None,
    }
}

/// "s02" as a part of the name, "*.mkv, episode 0?" as globs, "/…/flags" as a regular expression;
/// matches a file's path joined with "/". Err: the regular expression does not parse.
pub fn mask_matcher(mask: &str) -> Result<regex::Regex, regex::Error> {
    let m = mask.trim();
    let last = m.rfind('/');
    if m.starts_with('/')
        && let Some(end) = last.filter(|&i| i > 0)
    {
        let flags = &m[end + 1..];
        return regex::RegexBuilder::new(&m[1..end])
            .case_insensitive(flags.is_empty() || flags.contains('i'))
            .multi_line(flags.contains('m'))
            .dot_matches_new_line(flags.contains('s'))
            .build();
    }
    let alts: Vec<String> = m
        .split(',')
        .map(str::trim)
        .map(|g| {
            let mut out = String::new();
            for c in g.chars() {
                match c {
                    '*' => out.push_str(".*"),
                    '?' => out.push('.'),
                    c if ".+^${}()|[]\\".contains(c) => {
                        out.push('\\');
                        out.push(c);
                    }
                    c => out.push(c),
                }
            }
            // A plain word is looked for anywhere; with a star or a question mark it is the whole.
            if g.contains(['*', '?']) { format!("(^|/){out}$") } else { out }
        })
        .filter(|g| !g.is_empty())
        .collect();
    regex::RegexBuilder::new(&alts.join("|"))
        .case_insensitive(true)
        .build()
}

struct Inputs {
    link: Entity<InputState>,
    /// Finds among the files (`files.rs`).
    mask: Entity<InputState>,
    _subs: Vec<Subscription>,
}

pub struct GateView {
    model: Entity<AppModel>,
    /// This one is in a window of its own (`views::add_window`), and the main window has another:
    /// `AppModel::gate_apart` says which of the two is open.
    apart: bool,
    /// The user made that window as big as they want it: the files fill it.
    pub roomy: bool,
    /// What went wrong, said in the dialog: in a window of its own there are no toasts.
    trouble: Option<String>,
    focus: DialogFocus,
    shown: Shown<()>,
    inputs: Option<Inputs>,
    /// The gate this state was set up for: a new one starts over.
    seen: Option<Gate>,
    kind: Kind,
    /// The torrent whose page is on screen: the only one, or one of the list (`at`).
    one: one::One,
    /// Several at once (`several.rs`); empty: only `one`. The open one's place in it is kept by a
    /// blank.
    all: Vec<one::One>,
    at: Option<usize>,
    last_id: u64,
    /// The link box's complaint.
    src_error: Option<String>,
    /// How long its text was: one pasted whole is opened at once.
    link_len: usize,
    folder: String,
    /// The folder was chosen with «Изменить…»: a category does not move it any more.
    by_hand: bool,
    air_folder: Option<String>,
    start_now: bool,
    ratio: Option<f32>,
    category: String,
    /// The category was chosen in the dialog ("None" included): the names and files the
    /// categories take (issue #19) do not change it any more.
    cat_by_hand: bool,
    /// What the disk says of `folder`.
    place: folder::Place,
    folders: folder_menu::FolderMenu,
    busy: bool,
    /// Another number for each opening: what an add started in one that is gone brings about is
    /// not for the next.
    gate_gen: u64,
    menus: Menus,
    /// qBittorrent's add options (Intake), set from Settings → Downloads for each new gate.
    adding: opts::Choice,
    body_scroll: ScrollHandle,
    files_scroll: ScrollHandle,
    file_lines: Lines,
    /// «Ещё параметры» is open. It stays as it was left: who sets them each time opens them once.
    opts_open: bool,
}

/// Text longer than this that came into the link's box at once was pasted.
const PASTED: usize = 12;

/// The air under the last thing in the body.
const BODY_END: f32 = 14.;

/// The height held for a link's files while they are looked for.
const WAIT_H: f32 = 150.;

const RATIOS: [Option<f32>; 5] = [Some(1.0), Some(1.5), Some(2.0), Some(3.0), None];

/// The ratio limits to choose from. One that is none of the five (set in the Web UI: 1.2×) has
/// its own place among them, so that the line says what will really be asked for.
fn ratio_choices(now: Option<f32>) -> Vec<Option<f32>> {
    let mut all = RATIOS.to_vec();
    if let Some(r) = now {
        match all.iter().position(|v| v.is_none_or(|v| v > r - 0.01)) {
            Some(i) if all[i].is_some_and(|v| (v - r).abs() < 0.01) => all[i] = now,
            Some(i) => all.insert(i, now),
            None => {}
        }
    }
    all
}

fn ratio_label(r: Option<f32>) -> String {
    match r {
        None => L("no limit", "без предела").to_owned(),
        Some(r) if r < 0.005 => L("don't seed", "не раздавать").to_owned(),
        Some(r) if (r * 10.0).fract().abs() < 0.001 => {
            crate::format::decimal(format!("{r:.1}×"))
        }
        Some(r) => crate::format::ratio(f64::from(r)),
    }
}

impl GateView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            apart: false,
            roomy: false,
            trouble: None,
            focus: DialogFocus::new(cx),
            shown: Shown::default(),
            inputs: None,
            seen: None,
            kind: Kind::Intake,
            one: one::One::new(Default::default(), None, cx),
            all: Vec::new(),
            at: None,
            last_id: 0,
            src_error: None,
            link_len: 0,
            folder: String::new(),
            by_hand: false,
            air_folder: None,
            start_now: true,
            ratio: Some(2.0),
            category: String::new(),
            cat_by_hand: false,
            place: Default::default(),
            folders: Default::default(),
            busy: false,
            gate_gen: 0,
            menus: Menus::default(),
            adding: Default::default(),
            body_scroll: ScrollHandle::new(),
            files_scroll: ScrollHandle::new(),
            file_lines: Lines::default(),
            opts_open: false,
        }
    }

    /// The dialog for a window of its own.
    pub fn apart(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        Self { apart: true, ..Self::new(model, cx) }
    }

    /// What the dialog is open for, if this is the one that is.
    fn gate<'m>(&self, m: &'m AppModel) -> Option<&'m Gate> {
        m.gate.as_ref().filter(|_| m.gate_apart == self.apart)
    }

    /// By how much its window is too low for the dialog, or, below zero, too high. None before it
    /// was drawn.
    pub fn lacks(&self) -> Option<gpui_kit::Pixels> {
        let body = &self.body_scroll;
        let over = body.max_offset().y;
        if over > px(0.) {
            return Some(over);
        }
        let parts = (0..).map_while(|i| body.bounds_for_item(i));
        let end = parts.map(|b| b.bottom()).reduce(|a, b| a.max(b))?;
        Some(end + px(BODY_END) - body.bounds().bottom())
    }

    /// The files of a link are looked for: when they come, the button stays under the pointer.
    pub fn holds_its_foot(&self) -> bool {
        !self.is_list() && self.one.is_link()
    }

    /// Nothing that comes in a moment would change its height: a file has been read.
    pub fn settled(&self) -> bool {
        self.ones().all(|one| !one.loading || one.is_link())
    }

    /// Runs `call` and says in the dialog what went wrong, or in a toast where there are some.
    fn act<T: Send + 'static>(
        &mut self,
        what: &'static str,
        call: crate::api::Call<T>,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Task<Option<T>> {
        self.trouble = None;
        if !self.apart {
            return self.model.update(cx, |m, cx| m.act(what, call, cx));
        }
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| match call.await {
            Ok(v) => Some(v),
            Err(e) => {
                let _ = this.update(cx, |this, cx| this.say_trouble(what, &e, cx));
                None
            }
        })
    }

    fn say_trouble(&mut self, what: &str, e: &anyhow::Error, cx: &mut Context<Self>) {
        if !self.apart {
            return self.model.update(cx, |m, cx| m.failed(what, e, cx));
        }
        self.trouble = Some(crate::model::failed_text(what, e));
        // The dialog went meanwhile.
        if self.gate(self.model.read(cx)).is_none() {
            self.model.update(cx, |m, cx| {
                m.tell_unseen(&crate::model::failed_text(what, e));
                m.failed(what, e, cx);
            });
        }
        self.body_scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
        cx.notify();
    }

    /// The card of the dialog: where its keys are.
    pub fn card(&self) -> gpui_kit::FocusHandle {
        self.focus.handle.clone()
    }

    fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inputs.is_some() {
            return;
        }
        let link = cx.new(|cx| {
            InputState::new(window, cx).placeholder(L(
                "magnet:?… or any https:// link",
                "magnet:?… или ссылка https://",
            ))
        });
        let mask = cx.new(|cx| {
            InputState::new(window, cx).placeholder(L(
                "part of a name, *.mkv or /regex/",
                "часть имени, *.mkv или /regex/",
            ))
        });
        let subs = vec![
            cx.subscribe(&link, |this, _, ev: &InputEvent, cx| match ev {
                InputEvent::Change => this.link_typed(cx),
                InputEvent::PressEnter { .. } => this.open_link(cx),
                _ => {}
            }),
            cx.subscribe(&mask, |this, _, ev: &InputEvent, cx| match ev {
                InputEvent::Change => {
                    this.find_again(cx);
                    cx.notify();
                }
                InputEvent::PressEnter { .. } => this.tick_found(cx),
                _ => {}
            }),
            // Back from Explorer, where something may have been deleted to make room.
            cx.observe_window_activation(window, |this, window, cx| {
                if window.is_window_active() && this.gate(this.model.read(cx)).is_some() {
                    this.look_at_folder(cx);
                }
            }),
        ];
        self.inputs = Some(Inputs {
            link,
            mask,
            _subs: subs,
        });
    }

    /// A new opening: everything the dialog itself keeps starts over. Its torrents come after
    /// (`several::sort_out`).
    fn reset(&mut self, g: &Gate, window: &mut Window, cx: &mut Context<Self>) {
        let m = self.model.read(cx);
        let settings = m.snap.as_deref().map(|s| &s.settings);
        let ratio = settings.map(|s| s.default_ratio_limit).unwrap_or(Some(2.0));
        let adding = settings.map(|s| s.adding.clone()).unwrap_or_default();
        let dir = m.add_folder(adding.auto_tmm);
        self.kind = g.kind;
        self.one = self.blank(cx);
        self.all.clear();
        self.at = None;
        self.src_error = None;
        self.trouble = None;
        self.link_len = 0;
        self.air_folder = None;
        // `--folder`: chosen already, for pictures.
        let given = self.model.update(cx, |m, _| m.gate_folder.take());
        self.by_hand = given.is_some();
        self.folder = given.unwrap_or(dir);
        self.category.clear();
        self.cat_by_hand = false;
        self.start_now = !adding.start_paused;
        self.adding = opts::Choice::from_settings(&adding);
        self.ratio = ratio;
        self.busy = false;
        self.gate_gen += 1;
        self.menus = Menus::default();
        if let Some(i) = &self.inputs {
            i.link.update(cx, |s, cx| s.set_value("", window, cx));
            i.mask.update(cx, |s, cx| s.set_value("", window, cx));
        }
        self.body_scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
        self.files_scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
        self.forget_folders();
        self.look_at_folder(cx);
    }

    /// The only torrent of the dialog takes the category whose names or files it matches (issue
    /// #19), unless one was chosen here; its folder follows, unless that was chosen too.
    fn file_alone_by_masks(&mut self, cx: &mut Context<Self>) {
        if self.cat_by_hand || self.kind != Kind::Intake || self.category == self.one.filed {
            return;
        }
        self.category.clone_from(&self.one.filed);
        self.usual_folder(cx);
    }

    /// The folder nobody chose: the category's, or the usual one.
    fn usual_folder(&mut self, cx: &mut Context<Self>) {
        if self.by_hand {
            return;
        }
        let m = self.model.read(cx);
        let auto = self.adding.auto_tmm;
        let categories = m.snap.as_deref().map(|s| s.settings.categories.as_slice());
        self.folder = opts::folder_of(
            auto,
            categories.unwrap_or_default(),
            &self.category,
            &m.add_folder(auto),
        );
        self.look_at_folder(cx);
    }

    fn set_kind(&mut self, kind: Kind, cx: &mut Context<Self>) {
        if self.kind == kind {
            return;
        }
        if self.model.read(cx).inbox.iter().any(|(k, _)| *k == self.kind) {
            // Those that came with it go the same way: a list, or one after another.
            return self.send_all(kind, cx);
        }
        self.kind = kind;
        self.model.update(cx, |m, cx| {
            if let Some(gate) = &mut m.gate {
                gate.kind = kind;
            }
            cx.notify();
        });
        // The two show a lone folder differently: what was opened by hand is not the same line.
        self.one.toggled.clear();
        self.load(self.one.id, cx);
        self.look_at_folder(cx);
        cx.notify();
    }

    /// What unfinished files end in (Settings → Downloads): no file can be named so.
    fn ending(&self, cx: &App) -> String {
        let snap = self.model.read(cx).snap.as_ref();
        snap.map(|s| s.settings.incomplete_suffix.clone()).unwrap_or_default()
    }

    /// The torrents asked for on the first page, or more of them.
    fn take_sources(&mut self, sources: Vec<Source>, cx: &mut Context<Self>) {
        let kind = self.kind;
        self.model.update(cx, |m, cx| m.ask_about(kind, sources, cx));
    }

    /// Another file in place of the one that is no torrent.
    fn replace_source(&mut self, s: Source, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.ask_again(cx));
        self.take_sources(vec![s], cx);
    }

    /// Back to the first page with the link in its box: one letter of it may be all that is wrong.
    fn edit_link(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(link) = self.one.source.clone() else {
            return;
        };
        self.model.update(cx, |m, cx| m.ask_again(cx));
        if let Some(i) = &self.inputs {
            // Not a paste: it waits to be put right.
            self.link_len = link.key().len();
            i.link.update(cx, |s, cx| s.set_value(link.key().to_owned(), window, cx));
            dialogs::focus_later(i.link.focus_handle(cx), window, cx);
        }
        cx.notify();
    }

    /// A link pasted whole is opened at once: what else would be done with it. One being typed
    /// waits for Enter.
    fn link_typed(&mut self, cx: &mut Context<Self>) {
        let Some(i) = &self.inputs else { return };
        let text = i.link.read(cx).value();
        let grew = text.len().saturating_sub(self.link_len);
        self.link_len = text.len();
        self.src_error = None;
        if grew > PASTED && self.on_first_page() {
            let (links, words) = super::links::parse_links(&text);
            if !links.is_empty() && words.is_empty() {
                return self.take_sources(links, cx);
            }
        }
        cx.notify();
    }

    /// Nothing is chosen yet: the page that asks for a file or a link.
    fn on_first_page(&self) -> bool {
        self.one.source.is_none() && !self.is_list()
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.folders.close(cx) {
            return;
        }
        if self.menus.close() {
            cx.notify();
            return;
        }
        if self.close_names(window, cx) || self.close_finder(window, cx) {
            return;
        }
        if self.at.is_some() {
            // Out of one torrent, back to the list of them.
            self.leave_page(cx);
            return;
        }
        self.model.update(cx, |m, cx| m.open_gate(None, cx));
    }

    fn open_link(&mut self, cx: &mut Context<Self>) {
        let Some(i) = &self.inputs else { return };
        let text = i.link.read(cx).value().to_string();
        // Several pasted at once come joined by spaces: the box keeps one line.
        let (links, words) = super::links::parse_links(&text);
        if !links.is_empty() && words.is_empty() {
            return self.take_sources(links, cx);
        }
        self.src_error = Some(
            L(
                "Paste a link that starts with magnet:? or with http:// / https:// and points to a .torrent.",
                "Вставьте ссылку, которая начинается с magnet:? или с http:// / https:// и ведёт на .torrent.",
            )
            .to_owned(),
        );
        cx.notify();
    }

    /// The system's picker of .torrent files, several at once.
    fn pick_torrents(&mut self, cx: &mut Context<Self>) {
        self.pick_paths(false, true, cx, |this, files, cx| {
            this.take_sources(files.into_iter().map(Source::File).collect(), cx)
        });
    }

    /// Ctrl+V outside a box: the links on the clipboard join what is here.
    fn paste(&mut self, cx: &mut Context<Self>) {
        let text = cx.read_from_clipboard().and_then(|c| c.text()).unwrap_or_default();
        let (links, _) = super::links::parse_links(&text);
        if !links.is_empty() && self.kind == Kind::Intake && !self.busy {
            self.take_sources(links, cx);
        }
    }

    /// A file or folder picker; `then` gets the chosen path.
    fn pick(
        &mut self,
        folder: bool,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, String, &mut Context<Self>) + 'static,
    ) {
        self.pick_paths(folder, false, cx, |this, paths, cx| {
            if let Some(path) = paths.into_iter().next() {
                then(this, path, cx);
            }
        });
    }

    fn pick_paths(
        &mut self,
        folder: bool,
        multiple: bool,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, Vec<String>, &mut Context<Self>) + 'static,
    ) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: !folder,
            directories: folder,
            multiple,
            prompt: None,
        });
        cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| match rx.await {
                Ok(Ok(Some(paths))) => {
                    let paths = paths.iter().map(|p| p.to_string_lossy().into_owned()).collect();
                    let _ = this.update(cx, |this, cx| then(this, paths, cx));
                }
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
                    let _ = this.update(cx, |this, cx| this.say_trouble(what, &e, cx));
                }
                _ => {}
            },
        )
        .detach();
    }

    fn save_torrent(&mut self, cx: &mut Context<Self>) {
        let Some(p) = &self.one.preview else { return };
        dialogs::save_torrent_dialog(
            self.model.clone(),
            p.info_hash.clone(),
            &p.name,
            dialogs::downloads_dir(),
            true,
            cx,
        );
    }

    /// The files of a link are sought right now: it can be downloaded whole without waiting
    /// for them. Not into Air, which has to know where its files lie, and not from an address
    /// that may be a page.
    fn can_start_early(&self) -> bool {
        self.one.sought() && self.one.is_sure_link() && self.kind == Kind::Intake
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        if self.is_list() {
            return self.start_all(cx);
        }
        if self.one.preview.as_ref().is_some_and(|p| p.already.is_some()) {
            return self.show_twin(cx);
        }
        if self.can_start_early() {
            // The dialog goes, the search goes on.
            self.start_early(&[self.one.id], cx);
            let done: Vec<Source> = self.one.source.iter().cloned().collect();
            self.model.update(cx, |m, cx| m.leave_gate(&done, cx));
            return;
        }
        // A name still in its box counts; one that cannot be holds the start back.
        if !self.take_name(cx) {
            return;
        }
        let (Some(p), Some(source)) = (self.one.preview.clone(), self.one.source.clone()) else {
            return;
        };
        let air = self.kind == Kind::Air;
        let kind = self.kind;
        let gate_gen = self.gate_gen;
        let own_files = || AddRequest {
            source: source.clone(),
            kind,
            folder: (p.air.as_ref().map(|c| c.folder.clone()))
                .or_else(|| self.air_folder.clone())
                .unwrap_or_default(),
            only_files: None,
            start_paused: false,
            ratio_limit: None,
            opts: Default::default(),
        };
        let req = if air { Some(own_files()) } else { self.request(&self.one, cx) };
        let Some(req) = req else { return };
        let from = req.source.clone();
        // A folder chosen by hand is kept for the next time once the torrent is in.
        let keep = (!air && self.keeps_folder(cx)).then(|| req.folder.clone());
        self.busy = true;
        cx.notify();
        let model = self.model.clone();
        let call = model.read(cx).backend().add(req);
        let task = self.act(L("Couldn't add the torrent", "Не удалось добавить"), call, cx);
        let apart = self.apart;
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let hash = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.gate_gen == gate_gen {
                    this.busy = false;
                    cx.notify();
                }
            });
            let Some(hash) = hash else { return };
            let text = match air {
                true => Lf!(
                    "“{name}” — checking the files, then seeding through the VPN",
                    "«{name}» — проверяем файлы и раздаём через VPN",
                    name = p.name,
                ),
                false => String::new(),
            };
            let same_gate = this
                .update(cx, |this, _| this.gate_gen == gate_gen)
                .unwrap_or(false);
            model.update(cx, |m, cx| {
                crate::views::have::added(m, &from, &hash);
                if let Some(folder) = &keep {
                    m.remember_add_folder(folder, cx);
                }
                if same_gate {
                    m.leave_gate(&[source], cx);
                    m.set_mode(kind, cx);
                    m.select(Some(hash.clone()), cx);
                }
                if apart && !m.shown {
                    return;
                }
                let show = crate::views::have::show_action(m, &hash);
                if air {
                    m.toast(text, ToastTone::Ok, None, show, cx);
                } else {
                    let words = crate::model_toasts::added_words;
                    m.toast_joined("added", p.name.clone(), ToastTone::Ok, None, show, words, cx);
                }
            });
        })
        .detach();
    }

    /// Whether this key is the Enter that downloads.
    fn enters(&self, e: &KeyDownEvent, window: &Window, cx: &App) -> bool {
        dialogs::enter::presses(e, &self.focus.handle, self.typing(window, cx), window)
            && self.menus.open.is_none()
            && !self.folders.is_open()
            && !self.one.names.menu_open()
    }

    /// The caret is in one of the dialog's boxes.
    fn typing(&self, window: &Window, cx: &App) -> bool {
        let inputs = self.inputs.iter().flat_map(|i| [&i.link, &i.mask]);
        inputs
            .chain(self.one.names.input())
            .any(|i| i.focus_handle(cx).contains_focused(window, cx))
    }

    // ---- drawing ------------------------------------------------------------------------------

    fn render_source(
        &self,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(i) = &self.inputs else {
            return div().into_any_element();
        };
        let link = i.link.clone();
        let focused = link.focus_handle(cx).contains_focused(window, cx);
        let air = self.kind == Kind::Air;
        let drop = div()
            .flex()
            .items_center()
            .gap(px(14.))
            .p(px(18.))
            .rounded(theme::r(10.))
            .border_1()
            .border_dashed()
            .border_color(p.line_2)
            .child(theme::icon(glyph::DOCUMENT, 24., p.k))
            .child(
                div()
                    .flex_1()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text)
                            .child(L(
                                "Drop a .torrent on the window",
                                "Перетащите .torrent в окно",
                            )),
                    )
                    .child(
                        div()
                            .text_color(p.text_3)
                            .child(L("or choose a file on disk", "или выберите файл на диске")),
                    ),
            )
            .child(
                btn(
                    "g-choose",
                    Btn::Ghost,
                    Size::Md,
                    Some(glyph::FOLDER_OPEN),
                    L("Choose .torrent…", "Выбрать .torrent…"),
                    false,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| this.pick_torrents(cx))),
            );
        let magnet = div()
            .flex()
            .items_center()
            .gap(px(10.))
            .pl(px(12.))
            .pr(px(6.))
            .py(px(6.))
            .rounded(theme::r(8.))
            .bg(p.raise_2)
            .border_1()
            .border_color(if self.src_error.is_some() {
                p.red
            } else if focused {
                p.text_3
            } else {
                gpui_kit::transparent_black()
            })
            .text_color(p.text_3)
            .child(glyph_el(glyph::LINK, 16.))
            .child(
                div().flex_1().min_w_0().text_color(p.text).child(
                    Input::new(&link)
                        .appearance(false)
                        .bordered(false)
                        .h(px(30.))
                        .px_0()
                        .font_family(theme::font_mono())
                        .text_size(theme::fs(13.)),
                ),
            )
            // Where the list of files comes from, for who wants to know.
            .child({
                let help = Explain::new("g-link", &[Term::Magnet], p);
                if air {
                    help.note(L(
                        "For Air, seeding through the VPN, the link opens through the adapter: the file list comes from the link's trackers (and from DHT if it's on for Air), and a .torrent over http downloads through the adapter too.",
                        "Для Эфира, раздачи через VPN, ссылка открывается через адаптер: список файлов приходит от трекеров из ссылки (и из DHT, если он включён для Эфира), .torrent по http скачивается тоже через адаптер.",
                    ))
                } else if self.model.read(cx).air_on() {
                    help.note(L(
                        "The file list comes from the link's trackers and DHT, over your regular internet connection.",
                        "Список файлов приходит от трекеров из ссылки и из DHT, через обычный интернет.",
                    ))
                } else {
                    help
                }
            })
            .child(
                btn(
                    "g-open-link",
                    Btn::Primary,
                    Size::Md,
                    None,
                    L("Open link", "Открыть ссылку"),
                    false,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| this.open_link(cx))),
            );
        // The other way round: one's own files, which have no .torrent yet.
        let (own_bg, own_press) = (p.raise, p.raise_2);
        let own = div()
            .id("g-own")
            .debug_selector(|| "g-own".into())
            .tab_index(0)
            .focus_visible(theme::key_wash)
            .key_spot()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(12.))
            .py(px(8.))
            .rounded(theme::r(8.))
            .text_color(p.text_2)
            .cursor_pointer()
            .hover(move |s| s.bg(own_bg))
            .active(move |s| s.bg(own_press))
            .child(glyph_el(glyph::CREATE, 16.))
            .child(L(
                "Share a folder or file…",
                "Поделиться папкой или файлом…",
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                let apart = this.apart;
                this.model.update(cx, |m, cx| {
                    m.open_gate(None, cx);
                    m.open_create(true, cx);
                    if apart {
                        cx.defer(crate::views::mini::show_main);
                    }
                })
            }));
        div()
            .pt(px(8.))
            .pb(px(8.))
            .flex()
            .flex_col()
            .child(drop)
            .child(
                div()
                    .my(px(10.))
                    .text_center()
                    .text_size(theme::fs(12.))
                    .text_color(p.text_3)
                    .child(L("or", "или")),
            )
            .child(magnet)
            .children(self.src_error.clone().map(|e| field_err(e, p)))
            .child(div().mt(px(12.)).mb(px(6.)).h(px(1.)).bg(p.line))
            .child(own)
            .into_any_element()
    }

    /// One of the two ways a torrent can go while seeding through a VPN is on: over the regular
    /// internet as a download, or one's own files through the adapter.
    fn way(&self, kind: Kind, adapter: &str, p: &Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let on = self.kind == kind;
        let (c, _) = p.accent(kind);
        let (hover, press, picked) = (p.raise_2, p.raise_3, theme::picked_bg(p));
        let (id, g, title, text) = match kind {
            Kind::Intake => (
                "gc-intake",
                glyph::INTAKE,
                L("Download", "Скачать"),
                L("over the regular internet, not the VPN", "через обычный интернет, не через VPN").to_owned(),
            ),
            Kind::Air => (
                "gc-air",
                glyph::AIR,
                L("Seed your own files", "Раздать свои файлы"),
                Lf!("only through {adapter}", "только через {adapter}"),
            ),
        };
        div()
            .id(id)
            .debug_selector(move || id.into())
            .key_stop()
            .flex_1()
            .min_w_0()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(12.))
            .py(px(10.))
            .rounded(theme::r(8.))
            .border_1()
            .cursor_pointer()
            .map(|d| {
                if on {
                    d.bg(picked).border_color(picked)
                } else {
                    d.border_color(p.line_2).hover(move |s| s.bg(hover)).active(move |s| s.bg(press))
                }
            })
            // The chosen way's glyph is filled.
            .child(theme::icon_inherit_as(g, 20., on).text_color(if on { c } else { p.text_2 }))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .child(div().font_weight(FontWeight::SEMIBOLD).text_color(p.text).child(title))
                    .child(
                        div()
                            .text_size(theme::fs(12.))
                            .line_height(theme::fs(16.))
                            .text_color(p.text_3)
                            .child(text),
                    ),
            )
            .on_click(cx.listener(move |this, _, _, cx| this.set_kind(kind, cx)))
    }

    /// The head of the dialog: what the torrent is called, and how big it is under it.
    fn head(&self, at_now: usize, all: usize) -> (SharedString, Option<SharedString>) {
        let Some(source) = &self.one.source else {
            return (L("Add a torrent", "Добавить торрент").into(), None);
        };
        let (title, sub) = match &self.one.preview {
            Some(p) if p.name.is_empty() => (p.info_hash.clone(), files::size_words(p)),
            Some(p) => (p.name.clone(), files::size_words(p)),
            None => (
                match source {
                    // What is wrong is wrong with this file.
                    Source::File(path) if self.one.error.is_some() => dialogs::leaf(path).to_owned(),
                    _ => super::links::name_of(source),
                },
                if self.one.loading && !matches!(source, Source::File(_)) {
                    L("The size is known once the files are found", "Размер узнаем, когда найдутся файлы")
                } else {
                    "\u{a0}"
                }
                .to_owned(),
            ),
        };
        // Several were opened together: which of them this is.
        let sub = if all < 2 { sub } else { Lf!("{at_now} of {all} · {sub}", "{at_now} из {all} · {sub}") };
        (title.into(), Some(sub.into()))
    }

    /// The place of the files while they are read or looked for.
    fn render_wait(&self, p: &Palette) -> Div {
        let air = self.kind == Kind::Air;
        let (text, more) = match &self.one.source {
            Some(Source::File(_)) | None => (L("Reading the .torrent…", "Читаем .torrent…"), None),
            Some(link) if !super::links::surely_torrent(link) => (
                L("Looking at what this address gives…", "Смотрим, что по этому адресу…"),
                None,
            ),
            _ if air => (
                L("Asking the link's trackers through the adapter…", "Спрашиваем трекеры из ссылки через адаптер…"),
                None,
            ),
            _ => (
                L("Looking for the files…", "Ищем файлы…"),
                Some(L(
                    "No need to wait: press Download, and all files are added as soon as they are found",
                    "Ждать не нужно: нажмите «Скачать», и загрузка начнётся, как только найдутся файлы",
                )),
            ),
        };
        div().flex_shrink_0().child(files::heading(L("Files", "Файлы"), p)).child(
            div()
                .min_h(px(self.one.held_h.max(54.)))
                .rounded(theme::r(8.))
                .border_1()
                .border_color(p.line)
                .flex()
                .flex_col()
                .items_center()
                .justify_center()
                .gap(px(6.))
                .p(px(14.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .text_color(p.text_2)
                        .child(dialogs::spinner("g-spin", 16., p))
                        .child(text),
                )
                .children(more.map(|more| {
                    div()
                        .text_center()
                        .text_size(theme::fs(12.))
                        .line_height(theme::fs(17.))
                        .text_color(p.text_3)
                        .child(more)
                })),
        )
    }

    /// The network the torrent goes through is not up yet: it waits in the list.
    fn render_net(&self, p: &Palette) -> Div {
        let air = self.kind == Kind::Air;
        let g = if air { glyph::UNPLUG } else { glyph::GLOBE };
        let text = if air {
            L(
                "The adapter isn't up right now. The torrent goes on the list, and traffic starts when the adapter appears.",
                "Адаптера сейчас нет. Добавим в список, а обмен начнётся, когда он появится.",
            )
        } else {
            L(
                "The network is starting; the torrent waits for it",
                "Сеть запускается, торрент подождёт её",
            )
        };
        let (c, bg) = (p.amber, p.amber.opacity(0.12));
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(12.))
            .py(px(10.))
            .mb(px(8.))
            .rounded(theme::r(8.))
            .bg(bg)
            .text_size(theme::fs(13.))
            .line_height(theme::fs(18.))
            .text_color(c)
            .child(glyph_el(g, 16.))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(theme::fs(13.))
                    .text_color(p.text_2)
                    .child(text),
            )
    }

}

impl Render for GateView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let gate = self.gate(self.model.read(cx)).cloned();
        // Come under a question, it takes the keys once that is answered.
        let covered = !self.apart && self.model.read(cx).gate_covered();
        let has_keys = gate.is_some() && (self.focus.open || !covered);
        let opened = self.focus.sync(has_keys, window, cx);
        self.ensure_inputs(window, cx);
        let fresh = self.follow(window, cx) || opened;
        self.after_space(cx);
        self.names_for_pictures(window, cx);
        self.look_there(cx);
        // Opened to ask for a link: the cursor waits in its box, so Ctrl+V pastes at once.
        // Once a source is chosen the box is gone: the focus goes back to the card, where Esc
        // and Tab still work.
        if gate.is_some()
            && let Some(i) = &self.inputs
        {
            let link = i.link.focus_handle(cx);
            if self.on_first_page() && fresh {
                dialogs::focus_later(link, window, cx);
            } else if !self.on_first_page() && link.is_focused(window) {
                dialogs::focus_later(self.focus.handle.clone(), window, cx);
            }
        }
        if gate.is_none() {
            self.menus.close();
            self.folders.close(cx);
        }
        // The view keeps what it shows: on its way out it looks as it was. A window of its own comes
        // and goes with it.
        let at = if self.apart {
            gate.is_some().then_some(dialogs::At { v: 1., leaving: false })
        } else {
            self.shown.tick_open(gate.is_some(), window, cx)
        };
        let Some(at) = at else {
            return div().into_any_element();
        };
        let p = tinted(&theme::colors(cx), self.kind);
        let air = self.kind == Kind::Air;

        let choice = self.model.read(cx).air_on();
        let (link_up, adapter, categories) = {
            let m = self.model.read(cx);
            let snap = m.snap.as_deref();
            let up = snap.is_some_and(|s| {
                if air {
                    s.link.is_up()
                } else {
                    s.intake_link.is_up()
                }
            });
            let adapter = snap.and_then(|s| match &s.link {
                Link::Up { adapter, .. } => Some(adapter.clone()),
                _ => None,
            });
            let cats = snap
                .map(|s| s.settings.categories.clone())
                .unwrap_or_default();
            (up, adapter, cats)
        };

        let preview = self.one.preview.clone();
        let check_res = preview.as_ref().and_then(|p| p.air.as_ref());
        let listed = self.one.listed.clone();
        let files = &listed.files;
        let chosen: Vec<&TreeFile> = if air {
            files.iter().collect()
        } else {
            files
                .iter()
                .filter(|f| self.one.sel.contains(&f.index))
                .collect()
        };
        let size: u64 = chosen.iter().map(|f| f.length).sum();
        let air_ready = air
            && check_res
                .as_ref()
                .is_some_and(|c| c.files_found == c.files_total);
        // Of the only torrent, or of the one whose page is open.
        let list = self.is_list();
        let already = preview.as_ref().and_then(|p| p.already);
        let gives_trackers = !air && {
            let link = self.one.source.as_ref().map_or("", |s| s.key());
            let twin = self.twin(self.model.read(cx));
            twin.zip(preview.as_ref()).is_some_and(|(t, p)| here::brings_trackers(p, link, t))
        };
        let refused = self.folder_refuses();
        let early = self.can_start_early() && !self.folder.is_empty() && !refused;
        let (going, going_size) = if list { self.going(cx) } else { (0, 0) };
        let ready = if list {
            going > 0 && !self.busy && !refused && !self.folder.is_empty()
        } else {
            early
            || preview.is_some()
            && !self.one.loading
            && !self.busy
            && if already.is_some() {
                // It leads to the one that is there.
                true
            } else if air {
                air_ready
            } else {
                !self.one.sel.is_empty()
                    && !self.folder.is_empty()
                    && !refused
                    && !self.one.names.refused()
            }
        };

        // Beside the button only what the head of the dialog has not said: that not all of it is
        // downloaded, that something stands in the way.
        let mut summary = if list { self.list_summary(going, going_size) } else { String::new() };
        if !list && preview.is_some() && already.is_none() {
            if !air {
                let (n, all) = (chosen.len(), files.len());
                summary = if n == all {
                    String::new()
                } else if n == 0 {
                    L("Tick at least one file", "Отметьте хотя бы один файл").to_owned()
                } else {
                    Lf!(
                        "{n} of {files}, {size}",
                        "{n} из {files}, {size}",
                        files = count(all as u64, ["file", "files"], ["файла", "файлов", "файлов"]),
                        size = bytes(size),
                    )
                };
            } else if let Some(c) = &check_res {
                summary = if air_ready {
                    String::new()
                } else {
                    let miss = c.files_total - c.files_found;
                    Lf!(
                        "Missing {miss} of {files_total}",
                        "Не хватает {miss} из {files_total}",
                        files_total = c.files_total,
                    )
                };
            } else {
                summary = L(
                    "Choose the folder with the files",
                    "Укажите папку с файлами",
                )
                .to_owned();
            }
        }

        // In sight whatever the list shows: the folder's card may have scrolled away.
        let missing = self.missing_room(cx).filter(|_| !air && (list || already.is_none()));
        if let Some(b) = missing {
            summary = Lf!("{size} short", "Не хватает {size}", size = bytes(b));
        }

        // Air's others wait for their turn.
        let (at_now, waiting) = {
            let m = self.model.read(cx);
            (m.gate_at, if air { m.inbox.len() } else { 0 })
        };
        let (title, sub) = if self.on_list() {
            self.list_head()
        } else {
            self.head(at_now, at_now + waiting)
        };

        // The body scrolls by itself (`Frame::body_scrolls`): a column the height of the room
        // the window leaves, the file list in it as tall as its rows, and the body the one thing
        // that scrolls (a list of more than `ROWS_GROW` rows keeps a box of its own).
        let scroll = self.body_scroll.clone();
        let scroll_body = || {
            div()
                .id("g-body")
                .track_scroll(&scroll)
                .key_scroll(&scroll)
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .px(px(24.))
                .pt(px(14.))
                .pb(px(BODY_END))
        };
        let inner_body = if self.on_first_page() {
            scroll_body().child(self.render_source(&p, window, cx))
        } else if self.at.is_some() {
            // One of the list: what it is made of. Where and how it goes is said for all of them.
            let b = div().flex_shrink_0().children(self.render_back(&p, cx));
            let files = self.render_files(true, &p, window, cx);
            scroll_body().child(b).children(files)
        } else {
            let mut b = div().flex_shrink_0().flex().flex_col();
            if choice && already.is_none() && !self.is_file() {
                let adapter = adapter.unwrap_or_else(|| L("the adapter", "адаптер").to_owned());
                b = b.child(
                    div()
                        .flex()
                        .gap(px(10.))
                        .mb(px(8.))
                        .child(self.way(Kind::Intake, &adapter, &p, cx))
                        .child(self.way(Kind::Air, &adapter, &p, cx)),
                );
            }
            if !link_up {
                b = b.child(self.render_net(&p));
            }
            if let Some(e) = &self.one.error {
                b = b.child(self.render_error(e, &p, cx));
            }
            b = b.children(self.render_twin(&p, cx));
            let known = preview.is_some() && !self.one.loading && already.is_none();
            if air && known {
                    let small: SharedString = match &check_res {
                        None => L(
                            "Choose the folder — we'll check that every file is there and the sizes match",
                            "Укажите папку — проверим, что все файлы на месте и размеры совпадают",
                        )
                        .into(),
                        Some(c) if air_ready => Lf!(
                            "All {files_total} are in place and the sizes match. The contents are verified after the start.",
                            "Все {files_total} на месте, размеры совпадают. Содержимое сверим после запуска.",
                            files_total = c.files_total,
                        )
                        .into(),
                        Some(c) => Lf!(
                            "Found {files_found} of {files_total}. Files marked red are missing or have a different size.",
                            "Найдено {files_found} из {files_total}. Отмеченные красным не найдены или другого размера.",
                            files_found = c.files_found,
                            files_total = c.files_total,
                        )
                        .into(),
                    };
                    b = b.child(folder_box(
                        check_res.as_ref().map(|_| air_ready),
                        check_res
                            .as_ref()
                            .map(|c| c.folder.clone())
                            .unwrap_or_else(|| {
                                L("Where are the files?", "Где лежат файлы?").to_owned()
                            }),
                        Some(small),
                        vec![
                            btn(
                                "g-air-folder",
                                Btn::Ghost,
                                Size::Sm,
                                None,
                                if check_res.is_some() {
                                    L("Another folder…", "Другая папка…")
                                } else {
                                    L("Choose folder…", "Выбрать папку…")
                                },
                                false,
                                &p,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pick(true, cx, |this, f, cx| {
                                    this.air_folder = Some(f);
                                    this.load(this.one.id, cx);
                                })
                            }))
                            .into_any_element(),
                        ],
                        &p,
                    ));
            }
            if !air && already.is_none() {
                b = b.children(self.render_category(&categories, &p, window, cx));
                b = b.child(self.render_folder(&p, cx));
                // Over the files: under them the line was cut by the buttons in every longer torrent.
                b = b.child(self.opts_header(self.opts_open, &p, cx));
                if self.opts_open {
                    b = b.child(self.render_opts(&p, window, cx));
                }
            }
            let files = if list {
                Some(self.render_all(&p, window, cx))
            } else if known {
                self.render_files(!air, &p, window, cx)
            } else {
                self.one.sought().then(|| self.render_wait(&p))
            };
            scroll_body().child(b).children(files)
        };
        let trouble = self.trouble.clone().map(|text| {
            let edge = div().flex_shrink_0().px(px(24.)).pt(px(14.));
            edge.child(note(false, text, &p).mb(px(0.)).debug_selector(|| "g-trouble".into()))
        });
        let body = div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .children(trouble)
            .child(inner_body)
            .children(scroll_thumb(&self.body_scroll, p.line_2))
            .children(self.names_menu(window, &p, cx))
            .children(self.folder_menu(window, cx))
            .into_any_element();

        let footer = (!self.on_first_page()).then(|| {
            let mut f = vec![
                div()
                    .flex_1()
                    .min_w_0()
                    .text_size(theme::fs(13.))
                    .font_features(theme::tnum())
                    .text_color(if missing.is_some() { p.red } else { p.text_2 })
                    .when(missing.is_some(), |d| d.debug_selector(|| "g-short".into()))
                    .child(summary.clone())
                    .children((!list).then(|| self.names_line(&p)).flatten())
                    .into_any_element(),
            ];
            if missing.is_some() {
                let words = L("Free up space…", "Освободить место…");
                f.push(
                    btn("g-space", Btn::Quiet, Size::Md, None, words, false, &p)
                        .on_click(cx.listener(|this, _, _, cx| {
                            let disk = crate::views::fixes::disk_of(&this.folder);
                            let apart = this.apart;
                            this.model.update(cx, |m, cx| {
                                m.open_space(Some(disk), cx);
                                if apart {
                                    // It is one of the main window's: this one waits beside it.
                                    cx.defer(crate::views::mini::show_main);
                                }
                            });
                        }))
                        .into_any_element(),
                );
            }
            if waiting > 0 {
                f.push(
                    btn(
                        "g-cancel-all",
                        Btn::Quiet,
                        Size::Md,
                        None,
                        L("Cancel all", "Отменить все"),
                        false,
                        &p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.model.update(cx, |m, cx| m.cancel_all_gates(cx))
                    }))
                    .into_any_element(),
                );
            }
            if gives_trackers {
                let words = L("Add new trackers", "Добавить новые трекеры");
                f.push(
                    btn("g-trackers", Btn::Ghost, Size::Md, None, words, self.busy, &p)
                        .tooltip(tip(L(
                            "Gives the torrent in your list the trackers it doesn't have yet",
                            "Добавит раздаче из списка трекеры, которых у неё нет",
                        )))
                        .when(!self.busy, |b| {
                            b.on_click(cx.listener(|this, _, _, cx| this.give_trackers(cx)))
                        })
                        .into_any_element(),
                );
            }
            f.push(
                btn(
                    "g-cancel",
                    Btn::Ghost,
                    Size::Md,
                    None,
                    L("Cancel", "Отмена"),
                    false,
                    &p,
                )
                .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)))
                .into_any_element(),
            );
            let label = if self.busy {
                L("Starting…", "Запускаем…")
            } else if already.is_some() && !list {
                L("Show in the list", "Показать в списке")
            } else if air {
                L("Seed", "Раздать")
            } else if self.start_now {
                L("Download", "Скачать")
            } else {
                L("Add paused", "Добавить на паузе")
            };
            // How many go with one press.
            let label: SharedString = if going > 1 && !self.busy {
                format!("{label} {going}").into()
            } else {
                label.into()
            };
            f.push(
                btn(
                    "g-start",
                    Btn::Primary,
                    Size::Md,
                    match (already.filter(|_| !list), air) {
                        (Some(_), _) => None,
                        (None, true) => Some(glyph::AIR),
                        (None, false) => Some(glyph::INTAKE),
                    },
                    label,
                    !ready,
                    &p,
                )
                .when(ready, |b| {
                    b.on_click(cx.listener(|this, _, _, cx| this.start(cx)))
                })
                .into_any_element(),
            );
            f
        });

        let frame = Frame {
            id: "gate",
            width: dialogs::LIST_W,
            title,
            sub,
            body,
            footer,
            at,
            body_scrolls: true,
        };
        let close = Rc::new(|this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
            this.close(window, cx)
        });
        let act = self.rename_act(&p, cx);
        // «Скачать» is pressed while a link's files are looked for: it stays under the pointer
        // whatever is found.
        let stays = !list && self.one.is_link() && !self.one.sought();
        let foot = self.one.foot.clone();
        let focus = &self.focus.handle;
        let card = if self.apart {
            dialogs::dialog_apart(frame, act, focus, &p, window, cx, close)
        } else {
            dialogs::dialog_on_foot(frame, act, (&foot, stays), focus, &p, window, cx, close)
        };
        div()
            .absolute()
            .top_0()
            .left_0()
            .size_full()
            .when(ready && gate.is_some(), |d| {
                d.capture_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                    if this.enters(e, window, cx) {
                        cx.stop_propagation();
                        this.start(cx);
                    }
                }))
            })
            .when(gate.is_some(), |d| {
                d.on_action(cx.listener(|this, _: &crate::app::FindTorrent, window, cx| {
                    this.find_files(window, cx)
                }))
                .on_action(cx.listener(|this, _: &RenameTorrent, window, cx| {
                    this.rename_alone(window, cx)
                }))
                .on_action(cx.listener(|this, _: &crate::app::PasteLink, _, cx| this.paste(cx)))
                .when(ready, |d| {
                    d.on_action(cx.listener(|this, _: &dialogs::enter::PressMain, _, cx| this.start(cx)))
                })
            })
            .child(card)
            .into_any_element()
    }
}

/// Why the files could not be had, in the reader's words.
fn why_not(e: &anyhow::Error) -> String {
    let text = format!("{e:#}");
    if super::links::gave_a_page(e) {
        return super::links::page_words().to_owned();
    }
    if ["Corrupt .torrent file", "Invalid .torrent file"].iter().any(|s| text.starts_with(s)) {
        // What the parser stumbled over says nothing to a reader.
        return L(
            "This isn't a .torrent file, or it's damaged",
            "Это не .torrent-файл, или он повреждён",
        )
        .to_owned();
    }
    if text.starts_with("Could not fetch magnet metadata within 60 seconds") {
        return L(
            "Nobody sent the list of files within a minute",
            "За минуту никто не прислал список файлов",
        )
        .to_owned();
    }
    crate::present::engine_text(&text)
}

impl GateView {
    /// The pencil beside the name of a torrent of one file, which has no list with a line for it.
    fn rename_act(&self, p: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let index = self.file_alone().filter(|_| self.can_rename() && !self.one.names.shows_alone())?;
        let id = SharedString::from(format!("g-ren-{index}"));
        let selector = id.to_string();
        let words = L("Rename the file (F2)", "Переименовать файл (F2)");
        Some(
            dialogs::icon_button(id, glyph_el(glyph::RENAME, 16.), 30., 40., 6., p.text_3, p.text, p)
                .debug_selector(move || selector)
                .tooltip(tip(crate::keys::shown(words)))
                .on_click(cx.listener(|this, _, window, cx| this.rename_alone(window, cx)))
                .into_any_element(),
        )
    }

    /// What went wrong with the files, and the ways on from it.
    fn render_error(&self, why: &str, p: &Palette, cx: &mut Context<Self>) -> Div {
        let button = |id: &'static str, label: &'static str| {
            btn(id, Btn::Ghost, Size::Sm, None, label, false, p)
        };
        let other = match &self.one.source {
            Some(Source::File(_)) => button("g-other-file", L("Another file…", "Другой файл…"))
                .on_click(cx.listener(|this, _, _, cx| {
                    this.pick(false, cx, |this, f, cx| this.replace_source(Source::File(f), cx))
                })),
            _ => button("g-edit-link", L("Edit link", "Изменить ссылку"))
                .on_click(cx.listener(|this, _, window, cx| this.edit_link(window, cx))),
        };
        let again = match self.one.source.clone().filter(|_| self.one.page) {
            // Asked again, a page is a page.
            Some(page) => button("g-open-page", super::links::open_page_label())
                .debug_selector(|| "g-open-page".into())
                .on_click(move |_, _, cx| crate::views::rss::open_web(page.key(), cx)),
            None => button("g-retry", L("Retry", "Повторить"))
                .on_click(cx.listener(|this, _, _, cx| this.load(this.one.id, cx))),
        };
        note(false, why.to_owned(), p)
            .debug_selector(|| "g-error".into())
            .child(div().flex_shrink_0().flex().gap(px(8.)).child(other).child(again))
    }

    /// The line that opens and closes the options (`dialogs::more_line`).
    fn opts_header(
        &self,
        open: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let mut said: Vec<String> = vec![
            if self.start_now {
                L("start now", "начать сразу")
            } else {
                L("add paused", "на паузе")
            }
            .to_owned(),
        ];
        if self.is_file() {
            return self.more_line(open, &said, p, cx);
        }
        said.push(match self.ratio {
            Some(r) if r < 0.005 => L("don't seed", "не раздавать").to_owned(),
            Some(r) => Lf!(
                "seed to {ratio}×",
                "раздавать до {ratio}×",
                ratio = crate::format::decimal(format!("{r:.1}")),
            ),
            None => L("seed with no limit", "раздавать без предела").to_owned(),
        });
        self.more_line(open, &said, p, cx)
    }

    /// The dialog has one thing to add, and that is a file from a link (issue #46).
    fn is_file(&self) -> bool {
        !self.is_list() && self.one.preview.as_ref().is_some_and(|p| p.direct.is_some())
    }

    fn more_line(&self, open: bool, said: &[String], p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        dialogs::more_line("g-more", open, said, p)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.opts_open = !open;
                cx.notify();
            }))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use crate::i18n::Lang;
    use super::*;

    #[test]
    fn a_ratio_of_ones_own_is_among_the_choices() {
        assert_eq!(ratio_choices(Some(2.0)), RATIOS);
        assert_eq!(ratio_choices(None), RATIOS);
        let own = ratio_choices(Some(1.2));
        assert_eq!(own[..3], [Some(1.0), Some(1.2), Some(1.5)]);
        assert_eq!(ratio_choices(Some(9.0))[4..], [Some(9.0), None]);
        assert_eq!(ratio_choices(Some(0.5))[0], Some(0.5));
    }

    #[test]
    fn links_are_magnets_or_http() {
        assert_eq!(
            link_source(" magnet:?xt=urn:btih:abc "),
            Some(Source::Magnet("magnet:?xt=urn:btih:abc".into()))
        );
        assert_eq!(
            link_source("HTTPS://x.org/a.torrent"),
            Some(Source::Url("HTTPS://x.org/a.torrent".into()))
        );
        assert_eq!(link_source("https://a b"), None);
        assert_eq!(link_source("C:\\a.torrent"), None);
        assert_eq!(link_source("https://"), None);
    }

    #[test]
    fn what_went_wrong_is_said_in_the_windows_language() {
        let _g = crate::i18n::TEST_LOCK.lock();
        let page = b"<html>404</html>";
        let no_torrent = bolttorrent_core::preflight::listing(page).unwrap_err();
        let nobody = anyhow::anyhow!("Could not fetch magnet metadata within 60 seconds");
        crate::i18n::set_lang(Lang::Ru);
        assert_eq!(why_not(&nobody), "За минуту никто не прислал список файлов");
        assert_eq!(why_not(&no_torrent), "Это не .torrent-файл, или он повреждён");
        crate::i18n::set_lang(Lang::En);
        assert_eq!(why_not(&no_torrent), "This isn't a .torrent file, or it's damaged");
        assert_eq!(why_not(&nobody), "Nobody sent the list of files within a minute");
    }

    #[test]
    fn masks_are_globs_or_regexes() {
        let m = mask_matcher("*.mkv, episode 0?").unwrap();
        assert!(m.is_match("Show/S01/a.MKV"));
        assert!(m.is_match("Show/episode 03"));
        assert!(!m.is_match("Show/episode 10"));
        assert!(!m.is_match("Show/a.mkv.txt"));
        let r = mask_matcher("/part [12]\\.iso/").unwrap();
        assert!(r.is_match("x/PART 1.iso"));
        assert!(!r.is_match("x/part 3.iso"));
        assert!(mask_matcher("/(/").is_err());
        let w = mask_matcher("s02, extras").unwrap();
        assert!(w.is_match("Show/Show.S02E01.mkv") && w.is_match("Extras/a.mkv"));
        assert!(!w.is_match("Show/Show.S01E02.mkv"));
    }
}
