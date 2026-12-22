//! The add dialog (components/Gate.tsx): a .torrent, magnet or link → preview → where and what
//! → add, for the tab it was opened on (green Air, blue Intake). Files dropped on the window,
//! Ctrl+O, Ctrl+V with a link and a second launch open it (`AppModel::receive`); closing it
//! opens the next waiting file (`AppModel::open_gate(None)`).

use crate::theme::KeyStop as _;
use std::{
    cell::RefCell,
    collections::{BTreeSet, HashMap, HashSet},
    rc::Rc,
};

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    AnyElement, App, AppContext as _, AsyncApp, Context, Div, Entity, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, PathPromptOptions, Render,
    ScrollHandle, SharedString, StatefulInteractiveElement as _, Styled as _, Subscription,
    WeakEntity, Window, div, prelude::FluentBuilder as _, px,
};

use crate::{
    api::{AddRequest, Kind, Link, Preview, Source},
    format::bytes,
    i18n::{L, Lang, count, lang},
    model::{AppModel, Gate, ToastTone},
    theme::{self, Palette, glyph},
    views::{
        dialogs::{
            self, Btn, DialogFocus, Frame, Menus, Shown, Size, btn, check, dialog, field_err,
            folder_box, glyph_el, input_frame, note, rich, scroll_thumb, select, tinted, tip, wait,
        },
        explain::{Explain, Term},
        list::viewport::{Lines, line_key},
        tree::{Node, TreeFile, build as build_tree, build_whole},
    },
};

/// qBittorrent's add options of the dialog (layout, stop condition, automatic management…).
pub(super) mod opts;
/// The names of the files and folders in the tree, changed before the start (issue #40).
mod names;
/// «Имя папки»: the name of the download's own folder.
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

/// Two links or more and nothing else in the link box: one a line, for «Add links».
pub fn several_links(text: &str) -> Option<String> {
    let (links, words) = super::links::parse_links(text);
    (links.len() > 1 && words.is_empty())
        .then(|| links.iter().map(|s| s.key()).collect::<Vec<_>>().join("\n"))
}

/// "*.mkv, episode 0?" as globs, "/…/flags" as a regular expression; matches a file's path
/// joined with "/" (`applyMask` of Gate.tsx). Err: the regular expression does not parse.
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
            format!("(^|/){out}$")
        })
        .collect();
    regex::RegexBuilder::new(&alts.join("|"))
        .case_insensitive(true)
        .build()
}

/// Before adding to Air: is the file on disk with the right size.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Status {
    Ok,
    Missing,
    Size,
}

struct Inputs {
    link: Entity<InputState>,
    mask: Entity<InputState>,
    /// «Имя папки» (`root.rs`).
    root: Entity<InputState>,
    _subs: Vec<Subscription>,
}

/// An add waiting for the files of its link (`GateView::early`): what to add, the toast that
/// says the search goes on, and the folder to remember once the torrent is in.
type Early = (AddRequest, u64, Option<String>);

pub struct GateView {
    model: Entity<AppModel>,
    focus: DialogFocus,
    shown: Shown<()>,
    inputs: Option<Inputs>,
    /// The gate this state was set up for: a new one starts over.
    seen: Option<Gate>,
    kind: Kind,
    source: Option<Source>,
    preview: Option<Rc<Preview>>,
    /// The files of `preview`, worked out once: a torrent may have thousands.
    listed: Rc<Listed>,
    loading: bool,
    /// What to add once the files the dialog looks for now are found: «Скачать» was pressed
    /// before that (`start_early`), the toast that said so, and the folder to remember if it was
    /// chosen by hand. The search takes it along, so a new one has its own.
    early: Rc<RefCell<Option<Early>>>,
    error: Option<String>,
    /// The link box's complaint.
    src_error: Option<String>,
    folder: String,
    /// The folder was chosen with «Изменить…»: a category does not move it any more.
    by_hand: bool,
    air_folder: Option<String>,
    sel: BTreeSet<u32>,
    start_now: bool,
    ratio: Option<f32>,
    category: String,
    /// The category was chosen in the dialog ("None" included): the names and files the
    /// categories take (issue #19) do not change it any more.
    cat_by_hand: bool,
    free: Option<u64>,
    busy: bool,
    /// The torrent whose files are on screen: switching Air/Intake keeps the choice.
    last_hash: Option<String>,
    /// Counters that drop late answers to an older preview or free-space question, and a
    /// generation counter so closing/reopening the dialog drops in-flight add completion side
    /// effects.
    req: u64,
    free_req: u64,
    gate_gen: u64,
    /// Folders opened or closed by hand (the default: open down to the second level).
    toggled: HashSet<String>,
    menus: Menus,
    /// qBittorrent's add options (Intake), set from Settings → Downloads for each new gate.
    adding: opts::Choice,
    /// Files the excluded names of the settings left out (shown as such in the tree).
    excluded: BTreeSet<u32>,
    body_scroll: ScrollHandle,
    files_scroll: ScrollHandle,
    file_lines: Lines,
    /// «Ещё параметры» opened or closed by hand; `None` follows the window (open only when it
    /// is tall, `OPTS_OPEN_H`).
    opts_open: Option<bool>,
    /// The name «Имя папки» was last given (`root.rs`); None: fill it afresh.
    root_said: Option<String>,
    /// The names of the files and folders (`names.rs`).
    names: names::Names,
}

/// From this window height the options under «Ещё параметры» start open.
const OPTS_OPEN_H: f32 = 900.;
/// Up to this many rows the file list grows with the body, which alone scrolls; a longer one
/// keeps a box of its own and draws only the rows in sight.
const ROWS_GROW: usize = 200;

/// The files of a preview as the dialog shows them.
#[derive(Default)]
struct Listed {
    files: Vec<TreeFile>,
    /// The files by folders; a lone top folder has a line of its own where it can be renamed.
    top: Option<Node>,
    /// For Air: what the check of the folder said of each.
    statuses: HashMap<u32, Status>,
}

impl Listed {
    /// `names`: what the files are called now; None for Air, which never renames them.
    fn of(preview: &Preview, names: Option<&names::Names>) -> Self {
        let files: Vec<TreeFile> = preview
            .files
            .iter()
            .map(|f| TreeFile {
                index: f.index,
                path: names
                    .and_then(|n| n.path(f.index))
                    .map_or_else(|| f.path.clone(), <[String]>::to_vec),
                length: f.length,
                have: None,
            })
            .collect();
        let mut statuses = HashMap::new();
        if let Some(c) = &preview.air {
            let missing: HashSet<&str> = c.missing.iter().map(String::as_str).collect();
            let wrong_size: HashSet<&str> = c.wrong_size.iter().map(String::as_str).collect();
            for f in &files {
                let rel = f.path.join(std::path::MAIN_SEPARATOR_STR);
                let status = if missing.contains(rel.as_str()) {
                    Status::Missing
                } else if wrong_size.contains(rel.as_str()) {
                    Status::Size
                } else {
                    Status::Ok
                };
                statuses.insert(f.index, status);
            }
        }
        let build = if names.is_some() { build_whole } else { build_tree };
        Self {
            top: Some(build(files.clone())),
            files,
            statuses,
        }
    }
}

/// One row of the file tree as it is unfolded now.
#[derive(Clone, Copy)]
enum Line<'a> {
    Dir(&'a Node, usize),
    File(&'a TreeFile, usize),
}

impl Line<'_> {
    fn key(&self) -> u64 {
        match self {
            Line::Dir(d, _) => line_key(&d.id),
            Line::File(f, _) => line_key(f.index),
        }
    }
}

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
        Some(r) if (r * 10.0).fract().abs() < 0.001 => {
            let s = format!("{r:.1}×");
            if lang() == Lang::Ru {
                s.replace('.', ",")
            } else {
                s
            }
        }
        Some(r) => crate::format::ratio(f64::from(r)),
    }
}

impl GateView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            focus: DialogFocus::new(cx),
            shown: Shown::default(),
            inputs: None,
            seen: None,
            kind: Kind::Intake,
            source: None,
            preview: None,
            listed: Rc::default(),
            loading: false,
            early: Rc::default(),
            error: None,
            src_error: None,
            folder: String::new(),
            by_hand: false,
            air_folder: None,
            sel: BTreeSet::new(),
            start_now: true,
            ratio: Some(2.0),
            category: String::new(),
            cat_by_hand: false,
            free: None,
            busy: false,
            last_hash: None,
            req: 0,
            free_req: 0,
            gate_gen: 0,
            toggled: HashSet::new(),
            menus: Menus::default(),
            adding: Default::default(),
            excluded: BTreeSet::new(),
            body_scroll: ScrollHandle::new(),
            files_scroll: ScrollHandle::new(),
            file_lines: Lines::default(),
            opts_open: None,
            root_said: None,
            names: names::Names::new(cx),
        }
    }

    fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inputs.is_some() {
            return;
        }
        let link = cx.new(|cx| {
            InputState::new(window, cx).placeholder(L(
                "magnet:?… or https://….torrent",
                "magnet:?… или https://….torrent",
            ))
        });
        let mask = cx.new(|cx| {
            InputState::new(window, cx).placeholder(L(
                "mask: *.mkv, episode 0?, or /regex/",
                "маска: *.mkv, серия 0? или /regex/",
            ))
        });
        let root = cx.new(|cx| InputState::new(window, cx));
        let subs = vec![
            cx.subscribe(&link, |this, _, ev: &InputEvent, cx| match ev {
                InputEvent::Change => {
                    if this.src_error.take().is_some() {
                        cx.notify();
                    }
                }
                InputEvent::PressEnter { .. } => this.open_link(cx),
                _ => {}
            }),
            cx.subscribe(&mask, |this, _, ev: &InputEvent, cx| match ev {
                InputEvent::Change => cx.notify(),
                InputEvent::PressEnter { .. } => this.apply_mask(cx),
                _ => {}
            }),
            cx.subscribe(&root, |_, _, ev: &InputEvent, cx| {
                if let InputEvent::Change = ev {
                    cx.notify();
                }
            }),
        ];
        self.inputs = Some(Inputs {
            link,
            mask,
            root,
            _subs: subs,
        });
    }

    /// A new gate: everything from what it was opened with.
    fn reset(&mut self, g: Gate, window: &mut Window, cx: &mut Context<Self>) {
        let m = self.model.read(cx);
        let settings = m.snap.as_deref().map(|s| &s.settings);
        let ratio = settings.map(|s| s.default_ratio_limit).unwrap_or(Some(2.0));
        let adding = settings.map(|s| s.adding.clone()).unwrap_or_default();
        let dir = m.add_folder(adding.auto_tmm);
        self.kind = g.kind;
        self.source = g.source;
        self.preview = None;
        self.loading = false;
        self.error = None;
        self.src_error = None;
        self.air_folder = None;
        // `--folder`: chosen already, for pictures.
        let given = self.model.update(cx, |m, _| m.gate_folder.take());
        self.by_hand = given.is_some();
        self.folder = given.unwrap_or(dir);
        self.category.clear();
        self.cat_by_hand = false;
        self.start_now = !adding.start_paused;
        self.adding = opts::Choice::from_settings(&adding);
        self.excluded.clear();
        self.ratio = ratio;
        self.busy = false;
        self.last_hash = None;
        self.gate_gen += 1;
        self.toggled.clear();
        self.menus = Menus::default();
        self.opts_open = None;
        self.root_said = None;
        self.names.reset(None, "");
        if let Some(i) = &self.inputs {
            i.link.update(cx, |s, cx| s.set_value("", window, cx));
            i.mask.update(cx, |s, cx| s.set_value("", window, cx));
            i.root.update(cx, |s, cx| s.set_value("", window, cx));
        }
        self.load(cx);
        self.load_free(cx);
    }

    /// Asks for the list of files (and, for Air, checks the chosen folder).
    fn load(&mut self, cx: &mut Context<Self>) {
        self.preview = None;
        let Some(source) = self.source.clone() else {
            return;
        };
        self.req += 1;
        let req = self.req;
        self.loading = true;
        self.error = None;
        let air = self.kind == Kind::Air;
        let call = self.model.read(cx).backend().preview(
            source,
            if air { self.air_folder.clone() } else { None },
            self.kind,
        );
        let model = self.model.clone();
        self.early = Rc::default();
        let early = self.early.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let r = call.await;
            let order = early.borrow_mut().take();
            if let Some((req, said, keep)) = order {
                // The folder chosen by hand is kept once the torrent is in.
                if super::links::add_found(&model, (req, said), r, cx).await
                    && let Some(folder) = keep
                {
                    model.update(cx, |m, cx| m.remember_add_folder(&folder, cx));
                }
                return;
            }
            let _ = this.update(cx, |this, cx| {
                if this.req != req {
                    return;
                }
                match r {
                    Ok(p) => {
                        let same = this.last_hash.as_deref() == Some(p.info_hash.as_str());
                        this.last_hash = Some(p.info_hash.clone());
                        if !same {
                            // Another torrent: «Имя папки» takes its name, the files theirs.
                            this.root_said = None;
                            let ending = this.ending(cx);
                            this.names.reset(Some(&p), &ending);
                        } else {
                            this.names.look_again();
                        }
                        // The excluded names of Settings → Downloads leave files unticked.
                        this.excluded = match this.model.read(cx).snap.as_deref() {
                            Some(s) => opts::excluded(&p, &s.settings.adding),
                            None => BTreeSet::new(),
                        };
                        if !(same && !this.sel.is_empty()) {
                            // A magnet's `so=` ticks only the files it names.
                            let offered: BTreeSet<u32> = match &p.select_only {
                                Some(so) => so.iter().copied().collect(),
                                None => p.files.iter().map(|f| f.index).collect(),
                            };
                            this.sel = offered
                                .iter()
                                .copied()
                                .filter(|i| !this.excluded.contains(i))
                                .collect();
                            if this.sel.is_empty() {
                                // Every file excluded: all offered ticked, the owner decides.
                                this.sel = offered.into_iter().collect();
                            }
                        }
                        this.list_files(&p);
                        this.preview = Some(Rc::new(p));
                        this.file_by_masks(cx);
                    }
                    Err(e) => this.error = Some(format!("{e:#}")),
                }
                this.loading = false;
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    /// A torrent whose files are known takes the category whose names or files it matches
    /// (issue #19), unless one was chosen here; its folder follows, unless that was chosen too.
    fn file_by_masks(&mut self, cx: &mut Context<Self>) {
        if self.cat_by_hand || self.kind != Kind::Intake {
            return;
        }
        let (Some(p), Some(snap)) = (self.preview.clone(), self.model.read(cx).snap.clone()) else {
            return;
        };
        let cats = &snap.settings.categories;
        let picked = opts::auto_category(cats, &p, &self.sel).unwrap_or_default();
        if picked == self.category {
            return;
        }
        self.category = picked;
        if !self.by_hand {
            let auto = self.adding.auto_tmm;
            let dir = self.model.read(cx).add_folder(auto);
            self.folder = opts::folder_of(auto, cats, &self.category, &dir);
            self.load_free(cx);
        }
    }

    /// Free space in Intake's folder.
    fn load_free(&mut self, cx: &mut Context<Self>) {
        self.free_req += 1;
        let req = self.free_req;
        if self.folder.is_empty() || self.kind == Kind::Air {
            self.free = None;
            return;
        }
        let call = self.model.read(cx).backend().free_space(&self.folder);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let r = call.await;
            let _ = this.update(cx, |this, cx| {
                if this.free_req == req {
                    this.free = r.ok().flatten();
                    cx.notify();
                }
            });
        })
        .detach();
    }

    fn set_kind(&mut self, kind: Kind, cx: &mut Context<Self>) {
        if self.kind == kind {
            return;
        }
        self.kind = kind;
        // The two show a lone folder differently: what was opened by hand is not the same line.
        self.toggled.clear();
        self.load(cx);
        self.load_free(cx);
        cx.notify();
    }

    /// A .torrent dropped on the window while the dialog asks for one: it takes it. False when
    /// it already has one (what was dropped then waits its turn).
    pub fn take_drop(&mut self, s: &Source, cx: &mut Context<Self>) -> bool {
        if self.source.is_some() || self.model.read(cx).gate.is_none() {
            return false;
        }
        self.set_source(s.clone(), cx);
        true
    }

    /// What unfinished files end in (Settings → Downloads): no file can be named so.
    fn ending(&self, cx: &App) -> String {
        let snap = self.model.read(cx).snap.as_ref();
        snap.map(|s| s.settings.incomplete_suffix.clone()).unwrap_or_default()
    }

    fn set_source(&mut self, s: Source, cx: &mut Context<Self>) {
        self.source = Some(s);
        self.sel.clear();
        self.last_hash = None;
        self.names.reset(None, "");
        self.toggled.clear();
        self.load(cx);
        cx.notify();
    }

    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menus.close() {
            cx.notify();
            return;
        }
        if self.close_names(window, cx) {
            return;
        }
        self.model.update(cx, |m, cx| m.open_gate(None, cx));
    }

    fn open_link(&mut self, cx: &mut Context<Self>) {
        let Some(i) = &self.inputs else { return };
        let text = i.link.read(cx).value().to_string();
        // Several links pasted at once (the box keeps one line, so they come joined by
        // spaces): read as one they made a broken magnet. They go to «Add links», as Ctrl+V
        // with several links does outside a text box.
        if let Some(lines) = several_links(&text) {
            self.model.update(cx, |m, cx| {
                m.gate = None;
                m.open_links(Some(lines), cx);
            });
            return;
        }
        match link_source(&text) {
            Some(s) => self.set_source(s, cx),
            None => {
                self.src_error = Some(
                    L(
                        "Paste a link that starts with magnet:? or with http:// / https:// and points to a .torrent.",
                        "Вставьте ссылку, которая начинается с magnet:? или с http:// / https:// и ведёт на .torrent.",
                    )
                    .to_owned(),
                );
                cx.notify();
            }
        }
    }

    /// A picker of a .torrent or a folder; `then` gets the chosen path.
    fn pick(
        &mut self,
        folder: bool,
        cx: &mut Context<Self>,
        then: impl FnOnce(&mut Self, String, &mut Context<Self>) + 'static,
    ) {
        let ask = if folder { crate::pick::paths } else { crate::pick::own_torrents };
        let rx = ask(PathPromptOptions {
            files: !folder,
            directories: folder,
            multiple: false,
            prompt: None,
        }, cx);
        let model = self.model.clone();
        cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| match rx.await {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        if !folder && !crate::pick::is_torrent(&path) {
                            let _ = this.update(cx, |this, cx| {
                                this.toast(
                                    L("Choose a .torrent file", "Выберите файл .torrent"),
                                    ToastTone::Error,
                                    cx,
                                );
                            });
                            return;
                        }
                        let path = path.to_string_lossy().into_owned();
                        let _ = this.update(cx, |this, cx| then(this, path, cx));
                    }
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
                    model.update(cx, |m, cx| m.failed(what, &e, cx));
                }
                _ => {}
            },
        )
        .detach();
    }

    fn toast(&self, text: impl Into<String>, tone: ToastTone, cx: &mut Context<Self>) {
        let text = text.into();
        self.model.update(cx, |m, cx| {
            m.toast(text, tone, None, None, cx);
        });
    }

    fn apply_mask(&mut self, cx: &mut Context<Self>) {
        let Some(i) = &self.inputs else { return };
        let m = i.mask.read(cx).value().trim().to_owned();
        if m.is_empty() {
            return;
        }
        if self.preview.is_none() {
            return;
        }
        let re = match mask_matcher(&m) {
            Ok(re) => re,
            Err(_) => {
                self.toast(
                    L(
                        "Couldn't read the mask: check the brackets in the regular expression",
                        "Маска не разобралась: проверьте скобки в регулярном выражении",
                    ),
                    ToastTone::Error,
                    cx,
                );
                return;
            }
        };
        // By the names in the tree, those given here too.
        let hit: BTreeSet<u32> = self
            .listed
            .files
            .iter()
            .filter(|f| re.is_match(&f.path.join("/")))
            .map(|f| f.index)
            .collect();
        if hit.is_empty() {
            let text = match lang() {
                Lang::En => format!("No files match “{m}”"),
                Lang::Ru => format!("По маске «{m}» ни одного файла"),
            };
            self.toast(text, ToastTone::Info, cx);
        } else {
            self.sel = hit;
            cx.notify();
        }
    }

    fn save_torrent(&mut self, cx: &mut Context<Self>) {
        let Some(p) = &self.preview else { return };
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
    /// for them. Not into Air, which has to know where its files lie.
    fn can_start_early(&self) -> bool {
        self.loading
            && self.kind == Kind::Intake
            && !matches!(self.source, None | Some(Source::File(_)))
    }

    /// «Скачать» before the files were found: the dialog goes, the search goes on, and all the
    /// files are added to the folder and the category chosen here.
    fn start_early(&mut self, cx: &mut Context<Self>) {
        let Some(source) = self.source.clone() else {
            return;
        };
        let name = super::links::short(source.key());
        let text = match (lang(), self.start_now) {
            (Lang::En, true) => {
                format!("Looking for the files of “{name}”. The download starts once they are found")
            }
            (Lang::En, false) => {
                format!("Looking for the files of “{name}”. It is added once they are found")
            }
            (Lang::Ru, true) => format!("Ищем файлы: «{name}». Начнём, как найдутся"),
            (Lang::Ru, false) => format!("Ищем файлы: «{name}». Добавим, как найдутся"),
        };
        let mut opts = self.add_options(cx);
        // Nobody ticked them: the excluded names of the settings hold.
        opts.files_chosen = false;
        let req = AddRequest {
            source,
            kind: Kind::Intake,
            folder: self.folder.clone(),
            only_files: None,
            start_paused: !self.start_now,
            ratio_limit: self.ratio,
            opts,
        };
        let said = self.model.update(cx, |m, cx| {
            m.open_gate(None, cx);
            m.toast(text, ToastTone::Info, Some(6), None, cx)
        });
        // A later dialog can turn remembering back on before this magnet resolves.
        let keep = (self.by_hand && self.model.read(cx).prefs.remembers_download_folder())
            .then(|| req.folder.clone());
        *self.early.borrow_mut() = Some((req, said, keep));
    }

    fn add_options(&self, cx: &App) -> crate::api::AddOptions {
        // Chosen here, or by the files the dialog showed: that holds ("" is none). Before the
        // files are known, and for Air, whose dialog offers none, the engine files it by them
        // (issue #19).
        let chosen = self.cat_by_hand || (self.preview.is_some() && self.kind == Kind::Intake);
        let mut opts = self.adding.options(
            (chosen || !self.category.is_empty()).then(|| self.category.clone()),
        );
        opts.folder_name = self.folder_name(cx);
        opts.renames = self.names.chosen();
        opts
    }

    fn start(&mut self, cx: &mut Context<Self>) {
        if self.can_start_early() {
            return self.start_early(cx);
        }
        // A name still in its box counts; one that cannot be holds the start back.
        if !self.take_name(cx) {
            return;
        }
        let (Some(p), Some(source)) = (self.preview.clone(), self.source.clone()) else {
            return;
        };
        let air = self.kind == Kind::Air;
        let kind = self.kind;
        let gate_gen = self.gate_gen;
        let req = AddRequest {
            source,
            kind,
            folder: if air {
                p.air
                    .as_ref()
                    .map(|c| c.folder.clone())
                    .or_else(|| self.air_folder.clone())
                    .unwrap_or_default()
            } else {
                self.folder.clone()
            },
            only_files: (!air && self.sel.len() != p.files.len())
                .then(|| self.sel.iter().copied().collect()),
            start_paused: !air && !self.start_now,
            ratio_limit: if air { None } else { self.ratio },
            opts: if air {
                Default::default()
            } else {
                self.add_options(cx)
            },
        };
        // Already here, with "merge trackers" on: the add only merges the trackers.
        let merging = p.already.is_some();
        // A folder chosen by hand is kept for the next time once the torrent is in.
        let keep = (!air
            && !merging
            && self.by_hand
            && self.model.read(cx).prefs.remembers_download_folder())
        .then(|| req.folder.clone());
        self.busy = true;
        cx.notify();
        let model = self.model.clone();
        let task = model.update(cx, |m, cx| {
            let call = m.backend().add(req);
            m.act(
                L("Couldn't add the torrent", "Не удалось добавить"),
                call,
                cx,
            )
        });
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let hash = task.await;
            let _ = this.update(cx, |this, cx| {
                if this.gate_gen == gate_gen {
                    this.busy = false;
                    cx.notify();
                }
            });
            let Some(hash) = hash else { return };
            let text = match (lang(), air) {
                _ if merging => match lang() {
                    Lang::En => format!("“{}” is already here — its trackers were merged", p.name),
                    Lang::Ru => format!("«{}» уже есть — трекеры объединены", p.name),
                },
                (Lang::En, true) => {
                    format!("“{}” — checking the files, then seeding through the VPN", p.name)
                }
                (Lang::Ru, true) => {
                    format!("«{}» — проверяем файлы и раздаём через VPN", p.name)
                }
                (Lang::En, false) => format!("“{}” — added", p.name),
                (Lang::Ru, false) => format!("«{}» — торрент добавлен", p.name),
            };
            let same_gate = this
                .update(cx, |this, _| this.gate_gen == gate_gen)
                .unwrap_or(false);
            model.update(cx, |m, cx| {
                if let Some(folder) = &keep {
                    m.remember_add_folder(folder, cx);
                }
                if same_gate {
                    m.open_gate(None, cx);
                    m.set_mode(kind, cx);
                    m.select(Some(hash), cx);
                }
                m.toast(text, ToastTone::Ok, None, None, cx);
            });
        })
        .detach();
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
                .on_click(cx.listener(|this, _, _, cx| {
                    this.pick(false, cx, |this, f, cx| {
                        this.set_source(Source::File(f), cx)
                    })
                })),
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
                "Share your own folder or file…",
                "Раздать свою папку или файл…",
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                this.model.update(cx, |m, cx| {
                    m.open_gate(None, cx);
                    m.open_create(true, cx);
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

    /// `.g-n`: a numbered circular badge and the step's label, and an optional note after it.
    /// The label is words, in the text face (12, semibold, as written): mono is for hashes,
    /// addresses and paths, and Cyrillic in bold mono capitals read foreign.
    fn step(label: &str, aside: Option<String>, p: &Palette) -> Div {
        let (badge, title) = label
            .split_once(" · ")
            .map(|(n, r)| (Some(n), r))
            .unwrap_or((None, label));
        div()
            .mt(px(16.))
            .mb(px(8.))
            .flex()
            .items_center()
            .gap(px(8.))
            .when_some(badge, |this, n| {
                this.child(
                    div()
                        .flex_shrink_0()
                        .size(px(20.))
                        .rounded_full()
                        .border_1()
                        .border_color(p.line_2)
                        .flex()
                        .items_center()
                        .justify_center()
                        .text_size(theme::fs(10.5))
                        .font_weight(FontWeight::SEMIBOLD)
                        .font_features(theme::tnum())
                        .text_color(p.text_2)
                        .child(n.to_owned()),
                )
            })
            .child(
                div()
                    .text_size(theme::fs(12.))
                    .line_height(theme::fs(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(title.to_owned()),
            )
            .when_some(aside, |this, a| {
                this.child(
                    div()
                        .text_size(theme::fs(12.))
                        .line_height(theme::fs(12.))
                        .text_color(p.text_3)
                        .child(a),
                )
            })
    }

    /// `.gc`: one of the two choices of step 1. `compact` (a short window): the glyph beside the
    /// title and the line under it in a tooltip, so the file list keeps room for its rows.
    fn choice(
        &self,
        kind: Kind,
        compact: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> gpui_kit::Stateful<Div> {
        let on = self.kind == kind;
        let (c, _) = p.accent(kind);
        let (hover, press) = (p.raise_2, p.raise_3);
        let (g, title, text) = match kind {
            Kind::Intake => (
                glyph::INTAKE,
                L("Download", "Скачать"),
                L(
                    "you don't have the files yet — download them, then seed up to the ratio limit",
                    "файлов ещё нет — скачаем, потом раздадим до предела",
                ),
            ),
            Kind::Air => (
                glyph::AIR,
                L("Seed your own files through the VPN", "Раздать свои файлы через VPN"),
                L(
                    "Air: only what's already on disk; nothing is written",
                    "Эфир: только то, что уже лежит на диске; ничего не пишем",
                ),
            ),
        };
        let id = match kind {
            Kind::Intake => "gc-intake",
            Kind::Air => "gc-air",
        };
        div()
            .id(id)
            .debug_selector(move || id.into())
            .flex_1()
            .min_w_0()
            .flex()
            .flex_col()
            .items_start()
            .gap(px(4.))
            .p(px(14.))
            .rounded(theme::r(16.))
            .border_1()
            .text_color(p.text_2)
            .cursor_pointer()
            .map(|this| {
                let picked = theme::picked_bg(p);
                if on {
                    this.bg(picked).border_color(picked)
                } else {
                    this.border_color(p.line_2)
                        .hover(move |s| s.bg(hover))
                        .active(move |s| s.bg(press))
                }
            })
            .map(|this| {
                let ring = div()
                    .flex_shrink_0()
                    .size(px(34.))
                    .rounded_full()
                    .border_1()
                    .border_color(if on { p.line_2 } else { p.line })
                    .text_color(if on { p.text } else { p.text_2 })
                    .flex()
                    .items_center()
                    .justify_center()
                    // The chosen way's glyph is filled.
                    .child(theme::icon_inherit_as(g, 16., on));
                let name = div()
                    .font_weight(FontWeight::BOLD)
                    .text_color(p.text)
                    .child(title);
                if compact {
                    this.child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .gap(px(10.))
                            .child(ring)
                            .child(name.flex_1().min_w_0())
                            .when(on, |this| {
                                this.child(theme::svg_icon_as("circle-check", 16., c, true))
                            }),
                    )
                    .tooltip(tip(text))
                } else {
                    this.child(
                        div()
                            .w_full()
                            .flex()
                            .items_center()
                            .justify_between()
                            .mb(px(4.))
                            .child(ring)
                            .when(on, |this| {
                                this.child(theme::svg_icon_as("circle-check", 16., c, true))
                            }),
                    )
                    .child(name)
                    .child(
                        div()
                            .text_size(theme::fs(12.))
                            .line_height(theme::fs(16.))
                            .child(text),
                    )
                }
            })
            .on_click(cx.listener(move |this, _, _, cx| this.set_kind(kind, cx)))
    }

    /// Which network it goes through. Without Air (`choice` false) there is one, so only its
    /// not being up yet is told.
    fn render_net(
        &self,
        link_up: bool,
        choice: bool,
        adapter: Option<String>,
        p: &Palette,
    ) -> Div {
        let air = self.kind == Kind::Air;
        let (c, bg) = if !link_up {
            (p.amber, p.amber.opacity(0.12))
        } else {
            (p.text_2, p.bg)
        };
        let g = if !air {
            glyph::GLOBE
        } else if link_up {
            glyph::SHIELD
        } else {
            glyph::UNPLUG
        };
        let adapter = adapter.unwrap_or_else(|| L("the adapter", "адаптер").to_owned());
        let text = if !choice {
            rich(
                &[(
                    L(
                        "The network is starting; the torrent waits for it",
                        "Сеть запускается, торрент подождёт её",
                    ),
                    None,
                )],
                p.text_2,
            )
        } else if !air {
            let tail = if link_up {
                L(
                    " · keeps working when the adapter is gone",
                    " · работает и без адаптера",
                )
            } else {
                L(
                    " · it is starting; the torrent waits for it",
                    " · сеть запускается, торрент подождёт её",
                )
            };
            rich(
                &[
                    (
                        L(
                            "Regular internet connection, not the VPN",
                            "Обычный интернет, не VPN",
                        ),
                        None,
                    ),
                    (tail, None),
                ],
                p.text_2,
            )
        } else if link_up {
            rich(
                &[
                    (L("Only through ", "Только через "), None),
                    (adapter.as_str(), Some((c, FontWeight::BOLD))),
                    (
                        L(
                            ": if the adapter goes away, traffic stops at once",
                            ": если адаптер пропадёт, обмен сразу остановится",
                        ),
                        None,
                    ),
                ],
                p.text_2,
            )
        } else {
            rich(
                &[(
                    L(
                        "The adapter isn't up right now. The torrent goes on the list, and traffic starts when the adapter appears.",
                        "Адаптера сейчас нет. Добавим в список, а обмен начнётся, когда он появится.",
                    ),
                    None,
                )],
                p.text_2,
            )
        };
        div()
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(12.))
            .py(px(10.))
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
                    .child(text),
            )
    }

    fn is_open(&self, d: &Node, depth: usize) -> bool {
        (depth < 2) != self.toggled.contains(&d.id)
    }

    /// The rows of the file tree (FileTree.tsx), flattened.
    fn unfold<'a>(&self, node: &'a Node, depth: usize, out: &mut Vec<Line<'a>>) {
        for d in &node.dirs {
            out.push(Line::Dir(d, depth));
            if self.is_open(d, depth) {
                self.unfold(d, depth + 1, out);
            }
        }
        out.extend(node.files.iter().map(|f| Line::File(f, depth)));
    }

    fn tree_row(
        &self,
        line: Line,
        editable: bool,
        statuses: &HashMap<u32, Status>,
        p: &Palette,
        window: &Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let hover = p.raise;
        match line {
            Line::Dir(d, depth) => {
                let files: Vec<u32> = d.all().iter().map(|f| f.index).collect();
                let size_all: u64 = d.all().iter().map(|f| f.length).sum();
                let on: Vec<u32> = if editable {
                    files
                        .iter()
                        .copied()
                        .filter(|i| self.sel.contains(i))
                        .collect()
                } else {
                    files.clone()
                };
                let size: u64 = if editable {
                    d.all()
                        .iter()
                        .filter(|f| self.sel.contains(&f.index))
                        .map(|f| f.length)
                        .sum()
                } else {
                    size_all
                };
                let open = self.is_open(d, depth);
                let id = d.id.clone();
                let path = names::folder_path(d);
                let under = path.clone();
                let naming = self.name_field(&path, window, p, cx);
                let label = div()
                    .flex()
                    .items_center()
                    .gap(px(4.))
                    .min_w_0()
                    .child(
                        crate::theme::svg_icon(
                            if open { "folder-open" } else { "folder" },
                            16.,
                            p.text_3,
                        )
                        .mr(px(2.)),
                    )
                    .child(div().min_w_0().truncate().child(d.name.clone()))
                    .children(self.name_buttons(&path, None, p, cx));
                let all_on = on.len() == files.len();
                let twisty_hover = p.raise_2;
                let row = div()
                    .id(SharedString::from(format!("ft-{}", d.id)))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .pl(px(depth as f32 * 18.))
                    .pr(px(12.))
                    .py(px(3.))
                    .min_h(px(30.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_size(theme::fs(13.))
                    .hover(move |s| s.bg(hover))
                    .child(
                        div()
                            .id(SharedString::from(format!("ft-tw-{}", d.id)))
                            .flex_shrink_0()
                            .size(px(24.))
                            .ml(px(-4.))
                            .rounded(theme::r(4.))
                            .flex()
                            .items_center()
                            .justify_center()
                            .text_color(p.text_3)
                            .cursor_pointer()
                            .key_stop()
                            .hover(move |s| s.bg(twisty_hover))
                            .child(glyph_el(
                                if open {
                                    glyph::CHEVRON_DOWN
                                } else {
                                    glyph::CHEVRON_RIGHT
                                },
                                12.,
                            ))
                            .on_click(cx.listener(move |this, _, _, cx| {
                                this.leave_names(&under);
                                if !this.toggled.remove(&id) {
                                    this.toggled.insert(id.clone());
                                }
                                cx.notify();
                            })),
                    )
                    .map(|this| {
                        if let Some(field) = naming {
                            this.child(named(theme::check_box(all_on, !on.is_empty(), p), field))
                        } else if editable {
                            let files = files.clone();
                            let tick = check(
                                SharedString::from(format!("ft-ck-{}", d.id)),
                                all_on,
                                !on.is_empty(),
                                label,
                                p,
                            );
                            this.child(
                                self.name_focus(tick, &path)
                                    .flex_1()
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            for f in &files {
                                                if all_on {
                                                    this.sel.remove(f);
                                                } else {
                                                    this.sel.insert(*f);
                                                }
                                            }
                                            cx.notify();
                                        },
                                    )),
                            )
                        } else {
                            this.child(label.flex_1())
                        }
                    })
                    .child(size_cell(bytes(size), p));
                let selector = format!("g-dir-{}", path.join("/"));
                self.name_line(row, path, cx)
                    .debug_selector(move || selector)
                    .into_any_element()
            }
            Line::File(f, depth) => {
                let name = f.path.last().cloned().unwrap_or_default();
                let on = !editable || self.sel.contains(&f.index);
                let index = f.index;
                let naming = self.name_field(&f.path, window, p, cx);
                let row = div()
                    .id(SharedString::from(format!("ft-f-{}", f.index)))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .pl(px(depth as f32 * 18. + 24.))
                    .pr(px(12.))
                    .py(px(3.))
                    .min_h(px(30.))
                    .text_size(theme::fs(13.))
                    .hover(move |s| s.bg(hover))
                    .map(|this| {
                        if let Some(field) = naming {
                            this.child(named(theme::check_box(on, false, p), field))
                        } else if editable {
                            let label = div()
                                .flex()
                                .items_center()
                                .gap(px(4.))
                                .min_w_0()
                                .child(
                                    div()
                                        .min_w_0()
                                        .text_color(if on { p.text } else { p.text_3 })
                                        .child(name.clone()),
                                )
                                .children(self.name_buttons(&f.path, Some(index), p, cx));
                            let tick = check(
                                SharedString::from(format!("ft-fc-{}", f.index)),
                                on,
                                false,
                                label,
                                p,
                            );
                            this.child(
                                self.name_focus(tick, &f.path)
                                    .flex_1()
                                    .on_click(cx.listener(
                                        move |this, _, _, cx| {
                                            if !this.sel.remove(&index) {
                                                this.sel.insert(index);
                                            }
                                            cx.notify();
                                        },
                                    )),
                            )
                        } else {
                            this.child(div().flex_1().min_w_0().truncate().child(name.clone()))
                        }
                    })
                    .when_some(
                        statuses.get(&f.index).copied().filter(|s| *s != Status::Ok),
                        |this, s| {
                            this.child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(theme::fs(11.))
                                    .whitespace_nowrap()
                                    .text_color(p.red)
                                    .child(if s == Status::Missing {
                                        L("missing on disk", "нет на диске")
                                    } else {
                                        L("size differs", "другой размер")
                                    }),
                            )
                        },
                    )
                    // Left out by the excluded names of Settings → Downloads.
                    .when(
                        editable && !on && self.excluded.contains(&f.index),
                        |this| {
                            this.child(
                                div()
                                    .flex_shrink_0()
                                    .text_size(theme::fs(11.))
                                    .whitespace_nowrap()
                                    .text_color(p.text_3)
                                    .child(L("excluded by name", "исключён по имени")),
                            )
                        },
                    )
                    .children(self.there_tag(index, f.length, p))
                    .child(size_cell(bytes(f.length), p));
                self.name_line(row, f.path.clone(), cx)
                    .debug_selector(move || format!("g-file-{index}"))
                    .into_any_element()
            }
        }
    }
}

/// A line whose name is being changed: its tick, still to be seen, and the box.
fn named(tick: Div, field: Div) -> Div {
    div()
        .flex_1()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(10.))
        .child(tick)
        .child(field)
}

/// `.ft-sz`.
fn size_cell(text: String, p: &Palette) -> Div {
    div()
        .ml_auto()
        .w(px(64.))
        .flex_shrink_0()
        .flex()
        .justify_end()
        .whitespace_nowrap()
        .text_size(theme::fs(12.))
        .font_weight(FontWeight::NORMAL)
        .font_features(theme::tnum())
        .text_color(p.text_3)
        .child(text)
}

impl Render for GateView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let gate = self.model.read(cx).gate.clone();
        let opened = self.focus.sync(gate.is_some(), window, cx);
        self.ensure_inputs(window, cx);
        self.sync_root(window, cx);
        self.names_for_pictures(window, cx);
        self.look_there(cx);
        let mut fresh = opened;
        if gate != self.seen {
            self.seen = gate.clone();
            if let Some(g) = gate.clone() {
                self.body_scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
                self.files_scroll
                    .set_offset(gpui_kit::point(px(0.), px(0.)));
                self.reset(g, window, cx);
                fresh = true;
            } else {
                self.gate_gen += 1;
            }
        }
        // Opened to ask for a link: the cursor waits in its box, so Ctrl+V pastes at once.
        // Once a source is chosen the box is gone: the focus goes back to the card, where Esc
        // and Tab still work.
        if gate.is_some()
            && let Some(i) = &self.inputs
        {
            let link = i.link.focus_handle(cx);
            if self.source.is_none() && fresh {
                dialogs::focus_later(link, window, cx);
            } else if self.source.is_some() && link.is_focused(window) {
                dialogs::focus_later(self.focus.handle.clone(), window, cx);
            }
        }
        if gate.is_none() {
            self.menus.close();
        }
        // The view keeps what it shows: on its way out it looks as it was.
        let Some(at) = self.shown.tick_open(gate.is_some(), window, cx) else {
            return div().into_any_element();
        };
        let p = tinted(&theme::colors(cx), self.kind);
        let air = self.kind == Kind::Air;

        // "Merge trackers": a torrent already here can be added again for its trackers (not a
        // private one, as in qBittorrent).
        let merge_on = self
            .model
            .read(cx)
            .snap
            .as_deref()
            .is_some_and(|s| s.settings.adding.merge_trackers);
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

        let preview = self.preview.clone();
        let check_res = preview.as_ref().and_then(|p| p.air.as_ref());
        let listed = self.listed.clone();
        let files = &listed.files;
        let chosen: Vec<&TreeFile> = if air {
            files.iter().collect()
        } else {
            files
                .iter()
                .filter(|f| self.sel.contains(&f.index))
                .collect()
        };
        let size: u64 = chosen.iter().map(|f| f.length).sum();
        let air_ready = air
            && check_res
                .as_ref()
                .is_some_and(|c| c.files_found == c.files_total);
        let already = preview.as_ref().and_then(|p| p.already);
        // The engine merges only into a download of Intake, never across the two networks.
        let merging = already == Some(Kind::Intake)
            && !air
            && merge_on
            && !preview.as_ref().is_some_and(|p| p.private);
        let early = self.can_start_early() && !self.folder.is_empty();
        let ready = early
            || preview.is_some()
            && !self.loading
            && !self.busy
            && if already.is_some() {
                merging
            } else if air {
                air_ready
            } else {
                !self.sel.is_empty()
                    && !self.folder.is_empty()
                    && self.root_problem(cx).is_none()
                    && !self.names.refused()
            };

        let n_files = |n: usize| count(n as u64, ["file", "files"], ["файл", "файла", "файлов"]);
        let mut summary = String::new();
        if early {
            summary = L(
                "All the files, once they are found",
                "Скачаем все файлы, как найдутся",
            )
            .to_owned();
        }
        if let Some(pv) = &preview {
            if !air {
                let n = n_files(chosen.len());
                let b = bytes(size);
                summary = match lang() {
                    Lang::En => format!("Will download {n}, {b}"),
                    Lang::Ru => format!("Скачаем {n}, {b}"),
                };
            } else if let Some(c) = &check_res {
                summary = if air_ready {
                    let n = n_files(files.len());
                    let b = bytes(pv.total_bytes);
                    match lang() {
                        Lang::En => format!("Will seed {n}, {b} — read-only"),
                        Lang::Ru => format!("Раздадим {n}, {b} — только чтение"),
                    }
                } else {
                    let miss = c.files_total - c.files_found;
                    match lang() {
                        Lang::En => format!("Missing {miss} of {}", c.files_total),
                        Lang::Ru => format!("Не хватает {miss} из {}", c.files_total),
                    }
                };
            } else {
                summary = L(
                    "Choose the folder with the files",
                    "Укажите папку с файлами",
                )
                .to_owned();
            }
        }

        let (at_now, waiting) = {
            let m = self.model.read(cx);
            (m.gate_at, m.inbox.len())
        };
        let sub = match &preview {
            Some(pv) => pv.name.clone(),
            // A magnet may say its name itself.
            None => (self.source.as_ref())
                .and_then(|s| super::links::name_in(s.key()))
                .unwrap_or_else(|| {
                    L("Getting the file list…", "получаем список файлов…").to_owned()
                }),
        };
        // Several were opened together: which of them this is.
        let all = at_now + waiting;
        let sub: SharedString = match lang() {
            _ if all < 2 => sub.into(),
            Lang::En => format!("{at_now} of {all} · {sub}").into(),
            Lang::Ru => format!("{at_now} из {all} · {sub}").into(),
        };
        // With nothing chosen yet the title says it all.
        let (title, sub) = if self.source.is_some() {
            (L("Before you start", "Перед запуском"), Some(sub))
        } else {
            (L("Add a torrent", "Добавить торрент"), None)
        };

        // The body scrolls by itself (`Frame::body_scrolls`): a column the height of the room
        // the window leaves, the file list in it as tall as its rows, and the body the one thing
        // that scrolls (a list of more than `ROWS_GROW` rows keeps a box of its own).
        let scroll_body = || {
            div()
                .id("g-body")
                .track_scroll(&self.body_scroll)
                .key_scroll(&self.body_scroll)
                .flex_1()
                .min_h_0()
                .overflow_y_scroll()
                .flex()
                .flex_col()
                .px(px(24.))
                .py(px(8.))
        };
        // The file list: up to six rows, down to three when the room is short.
        let mut files_list = None;
        let mut with_opts = false;
        let mut opts = None;
        let inner_body = if self.source.is_none() {
            scroll_body().child(self.render_source(&p, window, cx))
        } else {
            let source = self.source.clone();
            // Below the default window's height the two choices give up their second line (it
            // stays in a tooltip): the first thing to go, before the file list loses rows.
            let compact = window.viewport_size().height < px(800.);
            let mut b = div().flex_shrink_0().flex().flex_col();
            if choice {
                b = b
                    .child(Self::step(L("1 · What to do", "1 · Что делаем"), None, &p))
                    .child(
                        div()
                            .flex()
                            .gap(px(10.))
                            .child(self.choice(Kind::Intake, compact, &p, cx))
                            .child(self.choice(Kind::Air, compact, &p, cx)),
                    )
                    .child(Self::step(L("2 · Network", "2 · Сеть"), None, &p))
                    .child(self.render_net(link_up, choice, adapter, &p));
            } else if !link_up {
                b = b.child(self.render_net(link_up, choice, adapter, &p));
            }
            let files_step = if choice {
                L("3 · Files", "3 · Файлы")
            } else {
                L("Files", "Файлы")
            };
            let aside = preview.as_ref().map(|pv| {
                let mut s = format!("{}, {}", n_files(pv.files.len()), bytes(pv.total_bytes));
                if pv.private {
                    s.push_str(L(" · private tracker", " · закрытый трекер"));
                }
                s
            });
            // BEP 52: a v2 or hybrid torrent says so in a small chip after the step's line; its
            // hashes are in the chip's tooltip, not in the way of the folder (a newcomer's first
            // look at the files block).
            let format_chip = preview.as_ref().and_then(|pv| {
                let v2 = pv.info_hash_v2.as_ref()?;
                let (chip, full) = if v2.starts_with(&pv.info_hash) {
                    ("v2", format!("BitTorrent v2\nv2 {v2}"))
                } else {
                    (
                        "v1 + v2",
                        format!(
                            "{}\nv1 {}\nv2 {v2}",
                            L("Hybrid v1 + v2 (BEP 52)", "Гибрид v1 и v2 (BEP 52)"),
                            pv.info_hash
                        ),
                    )
                };
                Some(
                    div()
                        .id("g-bep52")
                        .px(px(6.))
                        .py(px(1.))
                        .rounded(theme::r(5.))
                        .border_1()
                        .border_color(p.line_2)
                        .text_size(theme::fs(10.5))
                        .text_color(p.text_2)
                        .child(chip)
                        .tooltip(tip(full)),
                )
            });
            b = b.child(Self::step(files_step, aside, &p).children(format_chip));
            if self.loading {
                let text = match (&source, air) {
                    (Some(Source::Magnet(_)), true) => L(
                        "Asking the link's trackers through the adapter…",
                        "Спрашиваем трекеры из ссылки через адаптер…",
                    ),
                    (Some(Source::Magnet(_)), false) => L(
                        "Asking the link's trackers and DHT…",
                        "Спрашиваем трекеры из ссылки и DHT…",
                    ),
                    _ => L("Reading the .torrent…", "Читаем .torrent…"),
                };
                b = b.child(wait("g-spin", text, &p));
            }
            if let Some(e) = &self.error {
                b = b.child(
                    note(false, e.clone(), &p).child(
                        btn(
                            "g-retry",
                            Btn::Ghost,
                            Size::Sm,
                            None,
                            L("Retry", "Повторить"),
                            false,
                            &p,
                        )
                        .on_click(cx.listener(|this, _, _, cx| this.load(cx))),
                    ),
                );
            }
            if let Some(k) = already {
                let here = if k == Kind::Air {
                    L(
                        "This torrent is already seeded through the VPN.",
                        "Эта раздача уже идёт через VPN.",
                    )
                } else {
                    L(
                        "This torrent is already in the list.",
                        "Эта раздача уже есть в списке.",
                    )
                };
                let more = if merging {
                    L(
                        " Its new trackers will be added to the ones it has.",
                        " Новые трекеры добавятся к тем, что у неё есть.",
                    )
                } else if merge_on {
                    L(
                        " The trackers of a private torrent are not merged.",
                        " Трекеры закрытой раздачи не объединяются.",
                    )
                } else {
                    ""
                };
                b = b.child(note(true, format!("{here}{more}"), &p));
            }
            if preview.is_some() && !self.loading {
                if air {
                    let small: SharedString = match &check_res {
                        None => L(
                            "Choose the folder — we'll check that every file is there and the sizes match",
                            "Укажите папку — проверим, что все файлы на месте и размеры совпадают",
                        )
                        .into(),
                        Some(c) if air_ready => match lang() {
                            Lang::En => format!(
                                "All {} are in place and the sizes match. The contents are verified after the start.",
                                c.files_total
                            ),
                            Lang::Ru => format!(
                                "Все {} на месте, размеры совпадают. Содержимое сверим после запуска.",
                                c.files_total
                            ),
                        }
                        .into(),
                        Some(c) => match lang() {
                            Lang::En => format!(
                                "Found {} of {}. Files marked red are missing or have a different size.",
                                c.files_found, c.files_total
                            ),
                            Lang::Ru => format!(
                                "Найдено {} из {}. Отмеченные красным не найдены или другого размера.",
                                c.files_found, c.files_total
                            ),
                        }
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
                                    L("Choose another folder…", "Другая папка…")
                                } else {
                                    L("Choose folder…", "Выбрать папку…")
                                },
                                false,
                                &p,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.pick(true, cx, |this, f, cx| {
                                    this.air_folder = Some(f);
                                    this.load(cx);
                                })
                            }))
                            .into_any_element(),
                        ],
                        &p,
                    ));
                } else {
                    b = b.child(self.render_folder(Some(size), &p, cx));
                    b = b.children(self.render_root(window, &p, cx));
                    if let Some(i) = &self.inputs {
                        let mask = i.mask.clone();
                        let focused = mask.focus_handle(cx).contains_focused(window, cx);
                        let empty = mask.read(cx).value().trim().is_empty();
                        b = b.child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(8.))
                                .mb(px(8.))
                                .child(
                                    div()
                                        .flex_1()
                                        .min_w_0()
                                        .flex()
                                        .items_center()
                                        .gap(px(8.))
                                        .text_color(p.text_3)
                                        .child(glyph_el(glyph::FILTER, 16.))
                                        .child(
                                            input_frame(focused, false, &p)
                                                .flex_1()
                                                .min_w_0()
                                                .h(px(28.))
                                                .px(px(10.))
                                                .child(
                                                    Input::new(&mask)
                                                        .appearance(false)
                                                        .bordered(false)
                                                        .h(px(26.))
                                                        .px_0()
                                                        .text_size(theme::fs(12.)),
                                                ),
                                        ),
                                )
                                .child(
                                    btn(
                                        "g-mask",
                                        Btn::Ghost,
                                        Size::Sm,
                                        None,
                                        L("Select", "Выбрать"),
                                        empty,
                                        &p,
                                    )
                                    .when(!empty, |x| {
                                        x.on_click(
                                            cx.listener(|this, _, _, cx| this.apply_mask(cx)),
                                        )
                                    }),
                                )
                                .child(
                                    btn(
                                        "g-all",
                                        Btn::Quiet,
                                        Size::Sm,
                                        None,
                                        L("All", "Все"),
                                        false,
                                        &p,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            if let Some(pv) = &this.preview {
                                                this.sel =
                                                    pv.files.iter().map(|f| f.index).collect();
                                            }
                                            cx.notify();
                                        },
                                    )),
                                )
                                .child(
                                    btn(
                                        "g-none",
                                        Btn::Quiet,
                                        Size::Sm,
                                        None,
                                        L("None", "Ничего"),
                                        false,
                                        &p,
                                    )
                                    .on_click(cx.listener(
                                        |this, _, _, cx| {
                                            this.sel.clear();
                                            cx.notify();
                                        },
                                    )),
                                ),
                        );
                    }
                }
                // `.g-files`: the tree, a lone top folder unwrapped.
                let mut lines = Vec::new();
                if let Some(top) = &listed.top {
                    self.unfold(top, 0, &mut lines);
                }
                // One scroll: the list is as tall as its rows and the body scrolls (the wheel
                // used to move the list one moment and the dialog the next). A very long list
                // keeps a box of its own.
                let grows = lines.len() <= ROWS_GROW;
                self.names.in_a_box = !grows;
                let rows = if grows {
                    div().children(
                        lines
                            .iter()
                            .map(|l| self.tree_row(*l, !air, &listed.statuses, &p, window, cx)),
                    )
                } else {
                    let scroll = &self.files_scroll;
                    // The name being changed is drawn wherever its line is.
                    let held = self.names.held(window).and_then(|path| {
                        lines.iter().position(|l| match l {
                            Line::Dir(d, _) => {
                                path.last() == Some(&d.name) && names::folder_path(d) == path
                            }
                            Line::File(f, _) => f.path == path,
                        })
                    });
                    let part = self.file_lines.part(
                        scroll,
                        lines.len(),
                        30.,
                        |i| lines[i].key(),
                        held,
                        window,
                    );
                    let drawn = lines[part.range.clone()]
                        .iter()
                        .map(|l| {
                            let row = self.tree_row(*l, !air, &listed.statuses, &p, window, cx);
                            (l.key(), row)
                        })
                        .collect();
                    self.file_lines.list(part, drawn, scroll, cx.entity_id())
                };
                // The wheel over a list in its box moves the list, and the body only when the
                // list stands at its edge. It used to move both at once.
                let list_scroll = self.files_scroll.clone();
                // Past the edge the offset is put right only when the list is laid out again.
                let place = |s: &ScrollHandle| {
                    let most = s.max_offset().y.max(px(0.));
                    s.offset().y.clamp(-most, px(0.))
                };
                let stood = place(&list_scroll);
                files_list = Some(
                    div()
                        .relative()
                        .flex_shrink_0()
                        .when(!grows, move |d| {
                            d.h(px(360.)).on_scroll(move |_, _, cx| {
                                if place(&list_scroll) != stood {
                                    cx.stop_propagation();
                                }
                            })
                        })
                        .rounded(theme::r(8.))
                        .border_1()
                        .border_color(p.line)
                        .overflow_hidden()
                        .flex()
                        .flex_col()
                        .child(if grows {
                            div().id("g-files").py(px(4.)).child(rows)
                        } else {
                            div()
                                .id("g-files")
                                .track_scroll(&self.files_scroll)
                                .key_scroll(&self.files_scroll)
                                .flex_1()
                                .min_h_0()
                                .overflow_y_scroll()
                                .py(px(4.))
                                .child(rows)
                        })
                        .when(!grows, |d| {
                            d.children(scroll_thumb(&self.files_scroll, p.line_2))
                        })
                        .child(super::round_corners(
                            theme::r(8.),
                            1.,
                            Some(p.line),
                            p.surface,
                        )),
                );
                with_opts = !air;
            } else if self.can_start_early() {
                // Who does not want to pick files need not wait: where and how is chosen
                // already here.
                b = b.child(self.render_folder(None, &p, cx));
                with_opts = true;
            }
            if with_opts {
                // «Ещё параметры»: open by default only in a tall window, so a short one
                // gives its room to the files.
                let open = self
                    .opts_open
                    .unwrap_or(window.viewport_size().height.as_f32() >= OPTS_OPEN_H);
                opts = Some(
                    div()
                        .flex_shrink_0()
                        .child(self.opts_header(open, &categories, &p, cx))
                        .when(open, |d| {
                            d.child(self.render_opts(&categories, &p, window, cx))
                        }),
                );
            }
            scroll_body().child(b).children(files_list).children(opts)
        };
        let body = div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(inner_body)
            .children(scroll_thumb(&self.body_scroll, p.line_2))
            .children(self.names_menu(window, &p, cx))
            .into_any_element();

        let footer = self.source.as_ref().map(|source| {
            let mut f = vec![
                div()
                    .flex_1()
                    .text_size(theme::fs(13.))
                    .font_features(theme::tnum())
                    .text_color(p.text_2)
                    .child(summary.clone())
                    .children(self.names_line(&p))
                    .into_any_element(),
            ];
            if preview.is_some() && !matches!(source, Source::File(_)) {
                // Beside «Отменить все» only its icon: the words would push the summary out.
                let words = L("Save .torrent…", "Сохранить .torrent…");
                let short = waiting > 0;
                f.push(
                    btn(
                        "g-save",
                        Btn::Quiet,
                        Size::Md,
                        Some(glyph::SAVE),
                        if short { "" } else { words },
                        false,
                        &p,
                    )
                    .when(short, |b| b.gap_0().tooltip(tip(words)))
                    .on_click(cx.listener(|this, _, _, cx| this.save_torrent(cx)))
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
            } else if merging {
                L("Merge trackers", "Объединить трекеры")
            } else if air {
                L("Seed", "Раздать")
            } else if self.start_now {
                L("Download", "Скачать")
            } else {
                L("Add paused", "Добавить на паузе")
            };
            f.push(
                btn(
                    "g-start",
                    Btn::Primary,
                    Size::Lg,
                    Some(if air { glyph::AIR } else { glyph::INTAKE }),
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

        dialog(
            Frame {
                id: "gate",
                width: 640.,
                title: title.into(),
                sub,
                body,
                footer,
                at,
                body_scrolls: true,
            },
            &self.focus.handle,
            &p,
            window,
            cx,
            Rc::new(|this: &mut Self, window, cx| this.close(window, cx)),
        )
    }
}

/// Shared with Add Links. The preference takes effect immediately, but the folder
/// shown for the current download stays exactly as the user chose it.
pub(super) fn remember_folder_check(
    id: &'static str,
    model: &Entity<AppModel>,
    p: &Palette,
    cx: &App,
) -> AnyElement {
    let enabled = model.read(cx).prefs.remembers_download_folder();
    let model = model.clone();
    // Keep this on the folder line: a separate row can put the first file behind
    // the footer in a short window, leaving no part of the list to scroll.
    check(
        id,
        enabled,
        false,
        L("Remember folder", "Запоминать папку"),
        p,
    )
        .flex_shrink_0()
        .text_size(theme::fs(13.))
        .text_color(p.text)
        .debug_selector(move || id.into())
        .tooltip(tip(L(
            "Turning this off clears the saved folder and keeps the current selection.",
            "Если снять флажок, сохранённый путь будет сброшен. Выбранная сейчас папка не изменится.",
        )))
        .on_click(move |_, _, cx| {
            model.update(cx, |m, cx| {
                m.set_remember_download_folder(!enabled, None, cx);
            });
        })
        .into_any_element()
}

impl GateView {
    /// Where the files go, and whether they fit (`need`: their size, once it is known).
    fn render_folder(&self, need: Option<u64>, p: &Palette, cx: &mut Context<Self>) -> Div {
        let short = need.zip(self.free).filter(|(need, free)| free < need);
        let small: SharedString = match (short, self.free) {
            (Some((need, free)), _) => match lang() {
                Lang::En => format!(
                    "Not enough space: {} free, {} needed. Choose another folder or fewer files.",
                    bytes(free),
                    bytes(need)
                ),
                Lang::Ru => format!(
                    "Не хватает места: свободно {}, нужно {}",
                    bytes(free),
                    bytes(need)
                ),
            }
            .into(),
            (None, Some(free)) => match (lang(), need.is_some()) {
                (Lang::En, true) => format!("{} free — enough", bytes(free)),
                (Lang::Ru, true) => format!("Свободно {} — хватит", bytes(free)),
                (Lang::En, false) => format!("{} free", bytes(free)),
                (Lang::Ru, false) => format!("Свободно {}", bytes(free)),
            }
            .into(),
            (None, None) if self.adding.auto_tmm => L(
                "Automatic management: the folder of the category",
                "Автоуправление: папка категории",
            )
            .into(),
            (None, None) => opts::layout_hint(self.adding.layout).into(),
        };
        folder_box(
            short.map(|_| false),
            if self.folder.is_empty() {
                L("No folder chosen", "Папка не выбрана").to_owned()
            } else {
                self.folder.clone()
            },
            Some(small),
            vec![
                remember_folder_check("g-remember-folder", &self.model, p, cx),
                btn(
                    "g-folder",
                    Btn::Ghost,
                    Size::Sm,
                    None,
                    L("Change…", "Изменить…"),
                    false,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.pick(true, cx, |this, f, cx| {
                        this.folder = f;
                        this.by_hand = true;
                        // A folder chosen by hand: manual management.
                        this.adding.auto_tmm = false;
                        this.load_free(cx);
                        cx.notify();
                    })
                }))
                .into_any_element(),
            ],
            p,
        )
    }

    /// The line that opens and closes the options (`dialogs::more_line`).
    fn opts_header(
        &self,
        open: bool,
        categories: &[crate::api::Category],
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
        if !categories.is_empty() {
            said.push(if self.category.is_empty() {
                L("no category", "без категории").to_owned()
            } else {
                self.category.clone()
            });
        }
        said.push(match (self.ratio, lang()) {
            (Some(r), Lang::En) => format!("seed to {r:.1}×"),
            (Some(r), Lang::Ru) => format!("раздавать до {}×", format!("{r:.1}").replace('.', ",")),
            (None, Lang::En) => "seed with no limit".to_owned(),
            (None, Lang::Ru) => "раздавать без предела".to_owned(),
        });
        dialogs::more_line("g-more", open, &said, p)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.opts_open = Some(!open);
                cx.notify();
            }))
            .into_any_element()
    }

    /// `.g-opts`: start now, the category and the ratio limit (Intake).
    fn render_opts(
        &self,
        categories: &[crate::api::Category],
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        // When the three do not fit in one line (longer Russian labels), the last ones move
        // to a second line instead of overlapping.
        let mut row = div()
            .flex()
            .flex_wrap()
            .items_center()
            .justify_between()
            .gap(px(12.))
            .gap_y(px(8.))
            .mt(px(12.))
            .text_size(theme::fs(13.))
            .child(
                check(
                    "g-start-now",
                    self.start_now,
                    false,
                    L(
                        "Start now (in queue order)",
                        "Начать сразу (в порядке очереди)",
                    ),
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.start_now = !this.start_now;
                    cx.notify();
                })),
            );
        if !categories.is_empty() {
            let mut choices = vec![L("None", "Без категории").to_owned()];
            choices.extend(categories.iter().map(|c| c.name.clone()));
            let chosen = categories
                .iter()
                .position(|c| c.name == self.category)
                .map(|i| i + 1)
                .unwrap_or(0);
            let cats: Vec<crate::api::Category> = categories.to_vec();
            let sel = select(
                "g-cat",
                &choices,
                chosen,
                30.,
                p,
                window,
                cx,
                |this: &mut Self| &mut this.menus,
                Rc::new(move |this: &mut Self, i, _, cx| {
                    this.cat_by_hand = true;
                    if i == 0 {
                        this.category.clear();
                    } else if let Some(c) = cats.get(i - 1) {
                        this.category = c.name.clone();
                    }
                    if !this.by_hand {
                        let auto = this.adding.auto_tmm;
                        let dir = this.model.read(cx).add_folder(auto);
                        this.folder = opts::folder_of(auto, &cats, &this.category, &dir);
                        this.load_free(cx);
                    }
                    cx.notify();
                }),
                self.menus.open == Some("g-cat"),
            );
            row = row.child(
                div()
                    .flex_shrink_0()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .text_color(p.text_2)
                    .child(div().flex_shrink_0().child(L("Category", "Категория")))
                    .child(sel),
            );
        }
        let ratios = ratio_choices(self.ratio);
        let labels: Vec<String> = ratios.iter().map(|r| ratio_label(*r)).collect();
        let chosen = ratios.iter().position(|r| *r == self.ratio).unwrap_or(0);
        let ratio = select(
            "g-ratio",
            &labels,
            chosen,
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
        let row = row.child(
            div()
                .flex_shrink_0()
                .flex()
                .items_center()
                .gap(px(8.))
                .text_color(p.text_2)
                .child(L(
                    "After download, seed up to",
                    "Раздавать после загрузки до",
                ))
                .child(ratio),
        );
        div()
            .child(row)
            .child(self.render_more(categories, p, window, cx))
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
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
    fn several_links_in_the_box_go_to_add_links() {
        // Pasted from two lines: the one-line box joins them with a space.
        assert_eq!(
            several_links("magnet:?xt=urn:btih:aa magnet:?xt=urn:btih:bb").as_deref(),
            Some("magnet:?xt=urn:btih:aa\nmagnet:?xt=urn:btih:bb")
        );
        // One link, or links with other words among them, stay in the add dialog.
        assert_eq!(several_links("magnet:?xt=urn:btih:aa"), None);
        assert_eq!(
            several_links("magnet:?xt=urn:btih:aa&dn=Big Buck https://x.org/a.torrent"),
            None
        );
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
    }
}
