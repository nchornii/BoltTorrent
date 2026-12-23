//! Create a .torrent from a file or a folder, in one of two ways: for a friend, who gets a link
//! (`share.rs`), or for a tracker, with qBittorrent 5.3's options: format (v1, v2, hybrid), piece
//! size, trackers in tiers (an empty line starts the next tier), web seeds, comment, source,
//! private flag, leaving dot files out, aligning files to pieces (v1), where to save it, and
//! whether to seed it right away: over the regular network, or through the VPN while Air is on.
//! While it hashes, the progress is asked for every 400 ms; the creation can be cancelled.
//!
//! In `create/`: `draw` (the form, what was made, the buttons), `share` (a link for a friend).

mod draw;

use crate::theme::{KeyStop as _, Words as _};
use std::{rc::Rc, time::Duration};

use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::{
    AnyElement, App, AppContext as _, AsyncApp, Context, Div, Entity, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, KeyDownEvent, ParentElement as _, PathPromptOptions,
    Render, ScrollHandle, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::{
    api::{CreateRequest, Created, Kind, TorrentFormat},
    format::{bytes, percent},
    i18n::{L, Lf, count},
    model::{AppModel, ToastTone},
    theme::{self, Palette, glyph},
    views::dialogs::{
        Btn, DialogFocus, Frame, Menus, Shown, Size, btn, check, dialog, downloads_dir, enter, field,
        field_err, file_safe, folder_box, hint, input_frame, leaf, more_line, note, scroll_thumb,
        select, tinted, wait,
    },
};

/// For a friend: a link and nothing else to fill in.
mod share;

use share::Way;

/// The piece sizes of the select (16 KB to 64 MB, as qBittorrent); None lets the engine choose.
const PIECES: [Option<u64>; 13] = [
    None,
    Some(16 * 1024),
    Some(32 * 1024),
    Some(64 * 1024),
    Some(128 * 1024),
    Some(256 * 1024),
    Some(512 * 1024),
    Some(1024 * 1024),
    Some(2 * 1024 * 1024),
    Some(4 * 1024 * 1024),
    Some(8 * 1024 * 1024),
    Some(16 * 1024 * 1024),
    Some(32 * 1024 * 1024),
];

fn piece_labels() -> Vec<String> {
    PIECES
        .iter()
        .map(|p| match p {
            None => L("automatic", "сам подберу").to_owned(),
            Some(b) if *b < 1024 * 1024 => Lf!("{b} KB", "{b} КБ", b = b / 1024),
            Some(b) => Lf!("{b} MB", "{b} МБ", b = b / (1024 * 1024)),
        })
        .collect()
}

/// The torrent formats of the select, in its order.
const FORMATS: [TorrentFormat; 3] = [TorrentFormat::V1, TorrentFormat::Hybrid, TorrentFormat::V2];

fn format_labels() -> Vec<String> {
    [
        L("v1 (any client)", "v1 (для любого клиента)"),
        L("Hybrid (v1 + v2)", "Гибрид (v1 и v2)"),
        L("v2 only", "Только v2"),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// v1 "optimize alignment": pad files put files of at least this size at piece boundaries.
const ALIGN: [Option<u64>; 4] = [None, Some(1), Some(1024 * 1024), Some(16 * 1024 * 1024)];

fn align_labels() -> Vec<String> {
    [
        L("no", "нет"),
        L("every file", "каждый файл"),
        L("files over 1 MB", "файлы больше 1 МБ"),
        L("files over 16 MB", "файлы больше 16 МБ"),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// Where a torrent just made is seeded, in the select's order (with Air on).
const NETS: [Kind; 2] = [Kind::Air, Kind::Intake];

fn net_labels() -> Vec<String> {
    [
        L("through the VPN", "через VPN"),
        L("over the regular network", "через обычную сеть"),
    ]
    .iter()
    .map(|s| s.to_string())
    .collect()
}

/// Trackers one per line; an empty line starts the next tier (qBittorrent's way).
pub fn trackers_with_tiers(text: &str) -> (Vec<String>, Vec<u32>) {
    let (mut list, mut tiers) = (Vec::new(), Vec::new());
    let (mut tier, mut in_tier) = (0u32, false);
    for line in text.lines().map(str::trim) {
        if line.is_empty() {
            if in_tier {
                tier += 1;
                in_tier = false;
            }
            continue;
        }
        list.push(line.to_owned());
        tiers.push(tier);
        in_tier = true;
    }
    (list, tiers)
}

/// `^(https?|udp)://\S+$`, case-insensitive.
pub fn is_tracker(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    let rest = ["http://", "https://", "udp://"]
        .iter()
        .find_map(|p| lower.strip_prefix(p));
    rest.is_some_and(|r| !r.is_empty() && !r.contains(char::is_whitespace))
}

#[derive(Default, Clone)]
struct Errors {
    path: Option<String>,
    trackers: Option<String>,
    web_seeds: Option<String>,
    form: Option<String>,
}

struct Inputs {
    name: Entity<InputState>,
    trackers: Entity<TextareaState>,
    comment: Entity<InputState>,
    web_seeds: Entity<InputState>,
    source: Entity<InputState>,
}

pub struct CreateView {
    model: Entity<AppModel>,
    focus: DialogFocus,
    shown: Shown<()>,
    inputs: Option<Inputs>,
    path: String,
    /// The private tick as it was set by hand; until then it follows the trackers' box: an
    /// address in it makes the torrent private (`private_now`).
    private: Option<bool>,
    piece: usize,
    seed: bool,
    /// Index into `NETS`; counts while Air is on (`seed_on`).
    net: usize,
    /// Index into `FORMATS`.
    format: usize,
    /// Index into `ALIGN` (v1 only).
    align: usize,
    ignore_dotfiles: bool,
    busy: bool,
    progress: Option<(u64, u64)>,
    errors: Errors,
    done: Option<Created>,
    menus: Menus,
    scroll: ScrollHandle,
    /// The name box's placeholder: the leaf of the chosen path.
    name_ph: String,
    /// The rare fields are unfolded. It stays as it was left: who makes torrents every day
    /// opens them once.
    more: bool,
    /// For a friend or for a tracker.
    way: Way,
    /// Files and bytes of what was chosen, once counted, and the number of that count.
    weight: Option<(u64, u64)>,
    weighing: u64,
    /// The magnet link of what was made.
    link: Option<String>,
    /// It was copied a moment ago (the number of the press).
    copied: u32,
}

impl CreateView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            focus: DialogFocus::new(cx),
            shown: Shown::default(),
            inputs: None,
            path: String::new(),
            private: None,
            piece: 0,
            seed: true,
            net: 0,
            format: 0,
            align: 0,
            ignore_dotfiles: false,
            busy: false,
            progress: None,
            errors: Errors::default(),
            done: None,
            menus: Menus::default(),
            scroll: ScrollHandle::new(),
            name_ph: String::new(),
            more: false,
            way: Way::default(),
            weight: None,
            weighing: 0,
            link: None,
            copied: 0,
        }
    }

    /// Whether the torrent is private: as ticked, else as the trackers' box says.
    fn private_now(&self, cx: &App) -> bool {
        self.private.unwrap_or_else(|| {
            self.inputs
                .as_ref()
                .is_some_and(|i| !i.trackers.read(cx).value().trim().is_empty())
        })
    }

    /// What the folded fields are set to: the format and the piece size, and whatever else is
    /// not as it comes.
    fn more_said(&self, cx: &App) -> Vec<String> {
        let piece = match PIECES[self.piece] {
            None => L("automatic piece size", "размер куска подберём сами").to_owned(),
            Some(_) => Lf!(
                "pieces of {piece_labels}",
                "куски по {piece_labels}",
                piece_labels = piece_labels()[self.piece],
            ),
        };
        let mut said = vec![
            match FORMATS[self.format] {
                TorrentFormat::V1 => "v1",
                TorrentFormat::Hybrid => "v1 + v2",
                TorrentFormat::V2 => "v2",
            }
            .to_owned(),
            piece,
        ];
        if FORMATS[self.format] == TorrentFormat::V1 && ALIGN[self.align].is_some() {
            said.push(L("files aligned to pieces", "файлы выровнены по кускам").to_owned());
        }
        if let Some(i) = &self.inputs {
            let seeds = i.web_seeds.read(cx).value().split_whitespace().count() as u64;
            if seeds > 0 {
                said.push(count(
                    seeds,
                    ["web seed", "web seeds"],
                    ["веб-сид", "веб-сида", "веб-сидов"],
                ));
            }
            if !i.comment.read(cx).value().trim().is_empty() {
                said.push(L("with a comment", "с комментарием").to_owned());
            }
            let source = i.source.read(cx).value().trim().to_owned();
            if !source.is_empty() {
                said.push(Lf!("source {source}", "источник {source}"));
            }
        }
        if self.ignore_dotfiles {
            said.push(L("without dot files", "без файлов с точки").to_owned());
        }
        said
    }

    /// The network it is seeded on right away; `None`: it is only made.
    fn seed_on(&self, cx: &App) -> Option<Kind> {
        self.seed
            .then(|| self.model.read(cx).open_kind(NETS[self.net]))
    }

    fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inputs.is_some() {
            return;
        }
        let name = cx.new(|cx| InputState::new(window, cx));
        let trackers = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(3)
                .placeholder("https://tracker.example.org/announce")
        });
        let comment = cx.new(|cx| InputState::new(window, cx));
        let web_seeds =
            cx.new(|cx| InputState::new(window, cx).placeholder("https://mirror.example/files/"));
        let source = cx.new(|cx| InputState::new(window, cx));
        for s in [&name, &comment, &web_seeds, &source] {
            cx.observe(s, |_, _, cx| cx.notify()).detach();
        }
        cx.observe(&trackers, |_, _, cx| cx.notify()).detach();
        self.inputs = Some(Inputs {
            name,
            trackers,
            comment,
            web_seeds,
            source,
        });
    }

    /// A fresh form each time the dialog opens; while a creation still runs (the dialog was
    /// closed during it), the form it came from with its progress.
    fn reset(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.menus = Menus::default();
        if self.busy {
            return;
        }
        self.path.clear();
        self.private = None;
        self.piece = 0;
        self.seed = true;
        self.net = 0;
        self.format = 0;
        self.align = 0;
        self.ignore_dotfiles = false;
        self.busy = false;
        self.progress = None;
        self.errors = Errors::default();
        self.done = None;
        self.way = self.first_way(cx);
        self.weigh(cx);
        self.link = None;
        self.copied = 0;
        if let Some(i) = &self.inputs {
            i.name.update(cx, |s, cx| s.set_value("", window, cx));
            i.trackers.update(cx, |s, cx| s.set_value("", window, cx));
            i.comment.update(cx, |s, cx| s.set_value("", window, cx));
            i.web_seeds.update(cx, |s, cx| s.set_value("", window, cx));
            i.source.update(cx, |s, cx| s.set_value("", window, cx));
        }
    }

    /// Esc, the smoke and the close button. While the hashes are counted the dialog only goes
    /// out of the way: the creation goes on, its toast says when it is done (or why not), and
    /// opening the dialog again shows its progress. "Stop" stops it.
    fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        if self.menus.close() {
            cx.notify();
            return;
        }
        self.model.update(cx, |m, cx| m.open_create(false, cx));
    }

    fn pick(&mut self, folder: bool, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: !folder,
            directories: folder,
            multiple: false,
            prompt: None,
        });
        let model = self.model.clone();
        cx.spawn(
            async move |this: WeakEntity<Self>, cx: &mut AsyncApp| match rx.await {
                Ok(Ok(Some(paths))) => {
                    if let Some(path) = paths.into_iter().next() {
                        let _ = this.update(cx, |this, cx| {
                            this.choose(path.to_string_lossy().into_owned(), cx);
                        });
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

    /// The files are being hashed: another folder has to wait.
    pub fn busy(&self) -> bool {
        self.busy
    }

    /// What is to be shared.
    fn choose(&mut self, path: String, cx: &mut Context<Self>) {
        self.path = path;
        self.errors.path = None;
        self.weigh(cx);
        cx.notify();
    }

    /// The main button, by a press or Enter.
    fn press_main(&mut self, cx: &mut Context<Self>) {
        match (&self.done, self.way) {
            (Some(_), Way::Link) if self.link.is_some() => self.copy_link(cx),
            (Some(_), _) => self.model.update(cx, |m, cx| m.open_create(false, cx)),
            _ if self.busy => {}
            (None, Way::Link) => self.submit_link(cx),
            (None, Way::Tracker) => self.submit(cx),
        }
    }

    fn typing(&self, window: &Window, cx: &App) -> bool {
        self.inputs.as_ref().is_some_and(|i| {
            let lines = [&i.name, &i.comment, &i.web_seeds, &i.source];
            lines.iter().any(|s| s.focus_handle(cx).contains_focused(window, cx))
                || i.trackers.focus_handle(cx).contains_focused(window, cx)
        })
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let Some(i) = &self.inputs else { return };
        let name = i.name.read(cx).value().trim().to_owned();
        let comment = i.comment.read(cx).value().trim().to_owned();
        let source = i.source.read(cx).value().trim().to_owned();
        let (list, tiers) = trackers_with_tiers(&i.trackers.read(cx).value());
        let web_seeds: Vec<String> = i
            .web_seeds
            .read(cx)
            .value()
            .split_whitespace()
            .map(str::to_owned)
            .collect();
        let mut e = Errors::default();
        if let Some(bad) = web_seeds.iter().find(|w| {
            let lower = w.to_ascii_lowercase();
            !(lower.starts_with("http://") || lower.starts_with("https://")) || lower.len() < 10
        }) {
            e.web_seeds = Some(Lf!(
                "A web seed address starts with http:// or https://: {bad}",
                "Адрес веб-сида начинается с http:// или https://: {bad}",
            ));
        }
        if self.path.is_empty() {
            e.path = Some(
                L(
                    "Choose the file or folder to make the .torrent from.",
                    "Выберите файл или папку, из которых делать .torrent.",
                )
                .to_owned(),
            );
        }
        if let Some(bad) = list.iter().find(|t| !is_tracker(t)) {
            e.trackers = Some(Lf!(
                "A tracker address starts with http://, https:// or udp:// — this one doesn't: {bad}",
                "Адрес трекера начинается с http://, https:// или udp:// — не подходит: {bad}",
            ));
        }
        let private = self.private_now(cx);
        if private && list.is_empty() {
            e.trackers = Some(
                L(
                    "A private torrent needs a tracker: paste the announce URL from your tracker.",
                    "У закрытой раздачи должен быть трекер: вставьте адрес анонса со своего трекера.",
                )
                .to_owned(),
            );
        }
        let bad = e.path.is_some() || e.trackers.is_some() || e.web_seeds.is_some();
        // What is wrong is in sight.
        self.more |= e.web_seeds.is_some();
        self.errors = e;
        cx.notify();
        if bad {
            return;
        }
        let base = if !name.is_empty() {
            name.clone()
        } else if !leaf(&self.path).is_empty() {
            leaf(&self.path).to_owned()
        } else {
            "release".to_owned()
        };
        let file = format!("{}.torrent", file_safe(&base));
        let rx = cx.prompt_for_new_path(&downloads_dir(), Some(&file));
        let model = self.model.clone();
        let mut req = CreateRequest {
            path: self.path.clone(),
            name: (!name.is_empty()).then_some(name),
            trackers: list,
            private,
            piece_length: PIECES[self.piece],
            comment: (!comment.is_empty()).then_some(comment),
            output: String::new(),
            seed: self.seed_on(cx),
            format: FORMATS[self.format],
            tracker_tiers: tiers,
            web_seeds,
            source: (!source.is_empty()).then_some(source),
            ignore_dotfiles: self.ignore_dotfiles,
            align_files_from: if FORMATS[self.format] == TorrentFormat::V1 {
                ALIGN[self.align]
            } else {
                None
            },
        };
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let output = match rx.await {
                Ok(Ok(Some(path))) => path.to_string_lossy().into_owned(),
                Ok(Err(e)) => {
                    model.update(cx, |m, cx| {
                        m.failed(
                            L("Couldn't open the save dialog", "Не удалось открыть выбор места"),
                            &e,
                            cx,
                        )
                    });
                    return;
                }
                _ => return,
            };
            req.output = output;
            let _ = this.update(cx, |this, cx| this.make(req, cx));
        })
        .detach();
    }

    /// Makes the .torrent, telling how far the hashing got.
    fn make(&mut self, req: CreateRequest, cx: &mut Context<Self>) {
        self.busy = true;
        self.progress = None;
        cx.notify();
        let (model, seed, way) = (self.model.clone(), req.seed, self.way);
        let private = req.private;
        let backend = model.read(cx).backend();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            // Ask how far the hashing got while it runs.
            let poll = backend.clone();
            cx.spawn({
                let this = this.clone();
                async move |cx: &mut AsyncApp| {
                    loop {
                        cx.background_executor()
                            .timer(Duration::from_millis(400))
                            .await;
                        let busy = this.update(cx, |this, _| this.busy).unwrap_or(false);
                        if !busy {
                            break;
                        }
                        if let Ok(p) = poll.create_progress().await {
                            let _ = this.update(cx, |this, cx| {
                                if this.busy {
                                    this.progress = p;
                                    cx.notify();
                                }
                            });
                        }
                    }
                }
            })
            .detach();
            let res = backend.create_torrent(req).await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                this.progress = None;
                match res {
                    Ok(done) if way == Way::Link => this.link_of(done, cx),
                    Ok(done) => {
                        let refused = done.seed_error.is_some();
                        let up = (model.read(cx).snap.as_deref()).is_some_and(|s| s.link.is_up());
                        let text = match (&done.seed_error, seed) {
                            (Some(_), _) => {
                                format!("{} {}", made(&done.name), not_seeded(&done))
                            }
                            (None, None) => made(&done.name),
                            (None, Some(Kind::Intake)) => Lf!(
                                "“{name}” created and seeding",
                                "«{name}» создан и раздаётся",
                                name = done.name,
                            ),
                            (None, Some(Kind::Air)) => match up {
                                true => Lf!(
                                    "“{name}” created and seeding through the VPN",
                                    "«{name}» создан и раздаётся через VPN",
                                    name = done.name,
                                ),
                                false => Lf!(
                                    "“{name}” created. Seeding starts once the VPN adapter is back.",
                                    "«{name}» создан. Раздача начнётся, когда вернётся адаптер VPN.",
                                    name = done.name,
                                ),
                            },
                        };
                        let hash = done.info_hash.clone();
                        this.done = Some(done);
                        // The link of a private one would carry the owner's key of its tracker.
                        if seed.is_some() && !refused && !private {
                            this.fetch_link(hash.clone(), cx);
                        }
                        model.update(cx, |m, cx| {
                            if let Some(kind) = seed.filter(|_| !refused) {
                                m.set_mode(kind, cx);
                                m.select(Some(hash), cx);
                            }
                            // The page of the dialog says what is wrong, while it is open.
                            if !refused {
                                m.say(text, ToastTone::Ok, cx);
                            } else if !m.create_open {
                                m.say(text, ToastTone::Error, cx);
                            }
                        });
                    }
                    Err(err) if format!("{err:#}").contains("cancelled") => {
                        model.update(cx, |m, cx| {
                            m.say(
                                L("Creation cancelled", "Создание отменено").to_owned(),
                                ToastTone::Info,
                                cx,
                            )
                        });
                    }
                    Err(err) => {
                        let text = not_made(way, &format!("{err:#}"));
                        // Closed while it worked: nobody would see the note in the form.
                        if !model.read(cx).create_open {
                            model.update(cx, |m, cx| {
                                m.say(text.clone(), ToastTone::Error, cx)
                            });
                        }
                        this.errors = Errors {
                            form: Some(text),
                            ..Errors::default()
                        };
                    }
                }
                cx.notify();
            });
        })
        .detach();
    }
}

fn made(name: &str) -> String {
    Lf!("“{name}” created.", "«{name}» создан.")
}

/// Why nothing was made.
fn not_made(way: Way, why: &str) -> String {
    // The files could not be read; whatever else is wrong is said as it is.
    let read = why.strip_prefix("Could not create torrent: ");
    let why = crate::present::engine_text(read.unwrap_or(why));
    let why = why.trim_end_matches(crate::i18n::STOPS);
    let what = match way {
        Way::Link => L("Couldn't create the link", "Не получилось создать ссылку"),
        Way::Tracker => L("Couldn't create the .torrent", "Не получилось создать .torrent"),
    };
    let check = L(" Check that the files can be read.", " Проверьте, что файлы доступны для чтения.");
    format!(
        "{what}{colon}{}{end}{}",
        crate::present::after_colon(why),
        if read.is_some() { check } else { "" },
        colon = crate::i18n::colon(),
        end = crate::i18n::stop().trim_end(),
    )
}

/// Why the torrent just made is not seeded, and what to do.
fn not_seeded(done: &Created) -> String {
    let why = crate::present::engine_text(done.seed_error.as_deref().unwrap_or_default());
    let why = why.trim_end_matches(crate::i18n::STOPS);
    Lf!(
        "It wasn't added to the list: {why}. The .torrent file is ready: add it by hand.",
        "В\u{a0}список он не\u{a0}добавился: {why}. Файл .torrent готов: добавьте его вручную.",
    )
}

impl Render for CreateView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.model.read(cx).create_open;
        let opened = self.focus.sync(open, window, cx);
        self.ensure_inputs(window, cx);
        if opened {
            self.reset(window, cx);
        }
        // Dropped on «Раздать свои файлы», or on this dialog: that folder or file, seeded at once.
        if open
            && let Some(path) = self.model.update(cx, |m, _| m.create_path.take())
            && !self.busy
        {
            if self.done.is_some() {
                self.reset(window, cx);
            }
            self.choose(path, cx);
            self.seed = true;
            if opened && self.model.read(cx).air_on() {
                // The half of the window it was dropped on said «через VPN».
                self.way = Way::Tracker;
            }
        }
        if !open {
            self.menus.close();
        }
        // The form stays as it was until the dialog has gone; the next opening resets it.
        let Some(at) = self.shown.tick_open(open, window, cx) else {
            return div().into_any_element();
        };
        // `.gate-air`: in the colour of the network one's own files go out on.
        let air_on = self.model.read(cx).air_on();
        let link = self.way == Way::Link;
        let net = if link { Kind::Intake } else { Kind::Air };
        let p = tinted(&theme::colors(cx), self.model.read(cx).open_kind(net));
        if self.inputs.is_none() {
            return div().into_any_element();
        }

        let body = if let Some(done) = &self.done {
            if link && done.seed_error.is_none() {
                self.render_link(&p)
            } else {
                self.render_done(done, &p)
            }
        } else if link {
            self.render_what(&p, cx)
                .child(self.render_share(&p, cx))
                .children(self.render_state(&p))
                .into_any_element()
        } else {
            self.render_form(air_on, &p, window, cx)
        };

        let footer = self.footer(link, &p, cx);

        let scroll_body = div()
            .relative()
            .flex_1()
            .min_h_0()
            .col()
            .child(
                div()
                    .id("cr-body")
                    .track_scroll(&self.scroll)
                    .key_scroll(&self.scroll)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .px(px(24.))
                    .py(px(8.))
                    .pb(px(14.))
                    .child(body),
            )
            .children(scroll_thumb(&self.scroll, p.line_2))
            .into_any_element();

        let (title, sub) = match &self.done {
            Some(done) if link && done.seed_error.is_none() => (
                L("The link is ready", "Ссылка готова"),
                Some(format!("{} · {}", done.name, bytes(done.total_bytes))),
            ),
            _ if link => (L("Share a folder or file", "Поделиться папкой или файлом"), None),
            _ => {
                let sub = L(
                    "From your own file or folder, for example for a new release on a tracker",
                    "Из своего файла или папки, например для новой раздачи на трекере",
                );
                (L("Create .torrent", "Создать .torrent"), Some(sub.to_owned()))
            }
        };
        let card = dialog(
            Frame {
                id: "create",
                width: super::LIST_W,
                title: title.into(),
                sub: sub.map(Into::into),
                body: scroll_body,
                footer: Some(footer),
                at,
                body_scrolls: true,
            },
            &self.focus.handle,
            &p,
            window,
            cx,
            Rc::new(|this: &mut Self, window, cx| this.close(window, cx)),
        );
        div()
            .cover()
            .when(open, |d| {
                d.capture_key_down(cx.listener(|this, e: &KeyDownEvent, window, cx| {
                    let typing = this.typing(window, cx);
                    if enter::presses(e, &this.focus.handle, typing, window)
                        && this.menus.open.is_none()
                    {
                        cx.stop_propagation();
                        this.press_main(cx);
                    }
                }))
                .on_action(cx.listener(|this, _: &enter::PressMain, _, cx| this.press_main(cx)))
            })
            .child(card)
            .into_any_element()
    }
}

#[cfg(test)]
mod tests {
    use crate::i18n::Lang;
    use super::*;

    #[test]
    fn tracker_addresses() {
        assert!(is_tracker("http://bt.example.org/ann?pk=1"));
        assert!(is_tracker("UDP://tracker.opentrackr.org:1337/announce"));
        assert!(!is_tracker("bt.example.org/ann"));
        assert!(!is_tracker("http://"));
        assert!(!is_tracker("https://a b"));
    }

    #[test]
    fn why_nothing_was_made() {
        let say = |lang, way, why: &str| {
            crate::i18n::set_lang(lang);
            not_made(way, why)
        };
        let name = "To seed a file, the torrent name must match the file name";
        assert_eq!(
            say(Lang::Ru, Way::Tracker, name),
            "Не получилось создать .torrent: чтобы раздавать файл, торрент должен называться так же, как он."
        );
        let read = "Could not create torrent: Access is denied. (os error 5)";
        let said = say(Lang::En, Way::Link, read);
        assert!(said.starts_with("Couldn't create the link: "), "{said}");
        assert!(said.ends_with(" Check that the files can be read."), "{said}");
    }

    #[test]
    fn tracker_tiers_split_on_empty_lines() {
        let (list, tiers) = trackers_with_tiers("\n http://a/1 \nudp://b:1\n\n\n http://c/3\n\n");
        assert_eq!(list, ["http://a/1", "udp://b:1", "http://c/3"]);
        assert_eq!(tiers, [0, 0, 1]);
        assert_eq!(trackers_with_tiers(""), (vec![], vec![]));
    }
}
