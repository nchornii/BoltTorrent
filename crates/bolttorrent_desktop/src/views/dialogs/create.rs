//! Create a .torrent (components/Create.tsx) from a file or a folder, with qBittorrent 5.3's
//! options: format (v1, v2, hybrid), piece size, trackers in tiers (an empty line starts the
//! next tier), web seeds, comment, source, private flag, leaving dot files out, aligning files
//! to pieces (v1), where to save it, and whether to seed it right away: over the regular
//! network, or through the VPN while Air is on. While it hashes, the progress is asked for every
//! 400 ms; the creation can be cancelled.

use crate::theme::KeyStop as _;
use std::{rc::Rc, time::Duration};

use gpui_kit::component::input::{Input, InputState, Textarea, TextareaState};
use gpui_kit::{
    AnyElement, App, AppContext as _, AsyncApp, Context, Entity, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement, ParentElement as _, PathPromptOptions, Render,
    ScrollHandle, StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::{
    api::{CreateRequest, Created, Kind, TorrentFormat},
    format::{bytes, percent},
    i18n::{L, Lang, count, lang},
    model::{AppModel, ToastTone},
    theme::{self, glyph},
    views::dialogs::{
        Btn, DialogFocus, Frame, Menus, Shown, Size, btn, check, dialog, downloads_dir, field,
        field_err, file_safe, folder_box, hint, input_frame, leaf, more_line, note, scroll_thumb,
        select, tinted, wait,
    },
};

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
            Some(b) if *b < 1024 * 1024 => match lang() {
                Lang::En => format!("{} KB", b / 1024),
                Lang::Ru => format!("{} КБ", b / 1024),
            },
            Some(b) => match lang() {
                Lang::En => format!("{} MB", b / (1024 * 1024)),
                Lang::Ru => format!("{} МБ", b / (1024 * 1024)),
            },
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
        let piece = match (PIECES[self.piece], lang()) {
            (None, Lang::En) => "automatic piece size".to_owned(),
            (None, Lang::Ru) => "размер куска подберём сами".to_owned(),
            (Some(_), Lang::En) => format!("pieces of {}", piece_labels()[self.piece]),
            (Some(_), Lang::Ru) => format!("куски по {}", piece_labels()[self.piece]),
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
                said.push(match lang() {
                    Lang::En => format!("source {source}"),
                    Lang::Ru => format!("источник {source}"),
                });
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
        let rx = crate::pick::paths(PathPromptOptions {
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
                        let _ = this.update(cx, |this, cx| {
                            this.path = path.to_string_lossy().into_owned();
                            this.errors.path = None;
                            cx.notify();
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
            e.web_seeds = Some(match lang() {
                Lang::En => format!("A web seed address starts with http:// or https://: {bad}"),
                Lang::Ru => format!("Адрес веб-сида начинается с http:// или https://: {bad}"),
            });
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
            e.trackers = Some(match lang() {
                Lang::En => format!(
                    "A tracker address starts with http://, https:// or udp:// — this one doesn't: {bad}"
                ),
                Lang::Ru => format!(
                    "Адрес трекера начинается с http://, https:// или udp:// — не подходит: {bad}"
                ),
            });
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
        let rx = crate::pick::place(&downloads_dir(), &file, cx);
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
            let seed = req.seed;
            let backend = model.read_with(cx, |m, _| m.backend());
            if this
                .update(cx, |this, cx| {
                    this.busy = true;
                    this.progress = None;
                    cx.notify();
                })
                .is_err()
            {
                return;
            }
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
                    Ok(done) => {
                        let refused = done.seed_error.is_some();
                        let up = (model.read(cx).snap.as_deref()).is_some_and(|s| s.link.is_up());
                        let text = match (&done.seed_error, seed) {
                            (Some(_), _) => {
                                format!("{} {}", made(&done.name), not_seeded(&done))
                            }
                            (None, None) => made(&done.name),
                            (None, Some(Kind::Intake)) => match lang() {
                                Lang::En => format!("“{}” created and seeding", done.name),
                                Lang::Ru => format!("«{}» создан и раздаётся", done.name),
                            },
                            (None, Some(Kind::Air)) => match (lang(), up) {
                                (Lang::En, true) => {
                                    format!("“{}” created and seeding through the VPN", done.name)
                                }
                                (Lang::Ru, true) => {
                                    format!("«{}» создан и раздаётся через VPN", done.name)
                                }
                                (Lang::En, false) => format!(
                                    "“{}” created. Seeding starts once the VPN adapter is back.",
                                    done.name
                                ),
                                (Lang::Ru, false) => format!(
                                    "«{}» создан. Раздача начнётся, когда вернётся адаптер VPN.",
                                    done.name
                                ),
                            },
                        };
                        let hash = done.info_hash.clone();
                        this.done = Some(done);
                        model.update(cx, |m, cx| {
                            if let Some(kind) = seed.filter(|_| !refused) {
                                m.set_mode(kind, cx);
                                m.select(Some(hash), cx);
                            }
                            // The page of the dialog says what is wrong, while it is open.
                            if !refused {
                                m.toast(text, ToastTone::Ok, None, None, cx);
                            } else if !m.create_open {
                                m.toast(text, ToastTone::Error, None, None, cx);
                            }
                        });
                    }
                    Err(err) if format!("{err:#}").contains("cancelled") => {
                        model.update(cx, |m, cx| {
                            m.toast(
                                L("Creation cancelled", "Создание отменено").to_owned(),
                                ToastTone::Info,
                                None,
                                None,
                                cx,
                            )
                        });
                    }
                    Err(err) => {
                        let why = format!("{err:#}");
                        let why = why.trim_end_matches('.');
                        let text = match lang() {
                            Lang::En => format!(
                                "Couldn't create the .torrent: {why}. Check that the files can be read."
                            ),
                            Lang::Ru => format!(
                                "Не получилось создать .torrent: {why}. Проверьте, что файлы доступны для чтения."
                            ),
                        };
                        // Closed while it worked: nobody would see the note in the form.
                        if !model.read(cx).create_open {
                            model.update(cx, |m, cx| {
                                m.toast(text.clone(), ToastTone::Error, None, None, cx)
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

    fn render_done(&self, done: &Created, p: &theme::Palette) -> AnyElement {
        let made = Self::made_line(done, p);
        match &done.seed_error {
            Some(_) => div()
                .flex()
                .flex_col()
                .child(made)
                .child(note(false, not_seeded(done), p))
                .into_any_element(),
            None => made,
        }
    }

    fn made_line(done: &Created, p: &theme::Palette) -> AnyElement {
        div()
            .flex()
            .items_start()
            .gap(px(14.))
            .py(px(12.))
            .child(theme::icon(glyph::CHECK, 24., p.green))
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .child(
                        div()
                            .font_weight(FontWeight::BOLD)
                            .text_color(p.text)
                            .child(done.name.clone()),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .gap(px(4.))
                            .text_color(p.text_3)
                            .child(format!(
                                "{} · {}",
                                bytes(done.total_bytes),
                                L("hash", "хеш")
                            ))
                            .child(
                                div()
                                    .font_family(theme::font_mono())
                                    .text_size(theme::fs(12.))
                                    .child(done.info_hash.clone()),
                            ),
                    )
                    .when_some(done.info_hash_v2.clone(), |d, v2| {
                        d.child(
                            div()
                                .flex()
                                .flex_wrap()
                                .gap(px(4.))
                                .text_color(p.text_3)
                                .child(L("v2 hash", "хеш v2"))
                                .child(
                                    div()
                                        .font_family(theme::font_mono())
                                        .text_size(theme::fs(12.))
                                        .child(v2),
                                ),
                        )
                    })
                    .child(div().text_color(p.text_3).child(done.file.clone())),
            )
            .into_any_element()
    }
}

fn made(name: &str) -> String {
    match lang() {
        Lang::En => format!("“{name}” created."),
        Lang::Ru => format!("«{name}» создан."),
    }
}

/// Why the torrent just made is not seeded, and what to do.
fn not_seeded(done: &Created) -> String {
    let why = crate::present::engine_text(done.seed_error.as_deref().unwrap_or_default());
    let why = why.trim_end_matches('.');
    match lang() {
        Lang::En => format!(
            "It wasn't added to the list: {why}. The .torrent file is ready: add it by hand."
        ),
        Lang::Ru => format!(
            "В\u{a0}список он не\u{a0}добавился: {why}. Файл .torrent готов: добавьте его вручную."
        ),
    }
}

impl Render for CreateView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let open = self.model.read(cx).create_open;
        let opened = self.focus.sync(open, window, cx);
        self.ensure_inputs(window, cx);
        if opened {
            self.reset(window, cx);
            // Dropped on «Раздать свои файлы»: that folder or file, seeded at once.
            if let Some(path) = self.model.update(cx, |m, _| m.create_path.take())
                && !self.busy
            {
                self.path = path;
                self.seed = true;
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
        let p = tinted(&theme::colors(cx), self.model.read(cx).open_kind(Kind::Air));
        let Some(i) = &self.inputs else {
            return div().into_any_element();
        };
        let (name_s, trackers_s, comment_s) =
            (i.name.clone(), i.trackers.clone(), i.comment.clone());
        let (seeds_s, source_s) = (i.web_seeds.clone(), i.source.clone());
        let busy = self.busy;

        let body = if let Some(done) = &self.done {
            self.render_done(done, &p)
        } else {
            let leaf_name = leaf(&self.path).to_owned();
            let placeholder = if leaf_name.is_empty() {
                L("same as the folder", "как у папки").to_owned()
            } else {
                leaf_name
            };
            if self.name_ph != placeholder {
                self.name_ph = placeholder.clone();
                name_s.update(cx, |s, cx| s.set_placeholder(placeholder, window, cx));
            }
            let what = folder_box(
                self.errors.path.as_ref().map(|_| false),
                if self.path.is_empty() {
                    L("Nothing chosen", "Ничего не выбрано").to_owned()
                } else {
                    self.path.clone()
                },
                self.errors.path.clone().map(Into::into),
                vec![
                    btn(
                        "cr-folder",
                        Btn::Ghost,
                        Size::Sm,
                        None,
                        L("Folder…", "Папка…"),
                        false,
                        &p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.pick(true, cx)))
                    .into_any_element(),
                    btn(
                        "cr-file",
                        Btn::Ghost,
                        Size::Sm,
                        None,
                        L("File…", "Файл…"),
                        false,
                        &p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.pick(false, cx)))
                    .into_any_element(),
                ],
                &p,
            )
            .mb_0();
            let name_focused = name_s.focus_handle(cx).contains_focused(window, cx);
            let tr_focused = trackers_s.focus_handle(cx).contains_focused(window, cx);
            let cm_focused = comment_s.focus_handle(cx).contains_focused(window, cx);
            let name_box = input_frame(name_focused, false, &p)
                .h(px(32.))
                .px(px(10.))
                .child(
                    Input::new(&name_s)
                        .appearance(false)
                        .bordered(false)
                        .h(px(30.))
                        .px_0()
                        .text_size(theme::fs(13.)),
                );
            // The text box keeps its own padding (8 px 10 px at the medium size, as `.field
            // textarea`), so the frame has none.
            let trackers_box = input_frame(tr_focused, self.errors.trackers.is_some(), &p).child(
                Textarea::new(&trackers_s)
                    .appearance(false)
                    .bordered(false)
                    .font_family(theme::font_mono())
                    .text_size(theme::fs(13.))
                    .line_height(theme::fs(19.))
                    .h(px(2.4 * 19. + 16.)),
            );
            let trackers_box = trackers_box.debug_selector(|| "cr-trackers".into());
            let comment_box = input_frame(cm_focused, false, &p)
                .h(px(32.))
                .px(px(10.))
                .child(
                    Input::new(&comment_s)
                        .appearance(false)
                        .bordered(false)
                        .h(px(30.))
                        .px_0()
                        .text_size(theme::fs(13.)),
                );
            let one_line = |s: &Entity<InputState>, bad: bool, window: &Window, cx: &App| {
                input_frame(s.focus_handle(cx).contains_focused(window, cx), bad, &p)
                    .h(px(32.))
                    .px(px(10.))
                    .child(
                        Input::new(s)
                            .appearance(false)
                            .bordered(false)
                            .h(px(30.))
                            .px_0()
                            .text_size(theme::fs(13.)),
                    )
            };
            let seeds_box = one_line(&seeds_s, self.errors.web_seeds.is_some(), window, cx);
            let source_box = one_line(&source_s, false, window, cx);
            let formats = select(
                "cr-format",
                &format_labels(),
                self.format,
                32.,
                &p,
                window,
                cx,
                |this: &mut Self| &mut this.menus,
                Rc::new(|this: &mut Self, i, _, cx| {
                    this.format = i;
                    cx.notify();
                }),
                self.menus.open == Some("cr-format"),
            );
            // One network has nothing to choose.
            let net = (air_on && self.seed).then(|| {
                select(
                    "cr-net",
                    &net_labels(),
                    self.net,
                    28.,
                    &p,
                    window,
                    cx,
                    |this: &mut Self| &mut this.menus,
                    Rc::new(|this: &mut Self, i, _, cx| {
                        this.net = i;
                        cx.notify();
                    }),
                    self.menus.open == Some("cr-net"),
                )
            });
            let v1 = FORMATS[self.format] == TorrentFormat::V1;
            let align = v1.then(|| {
                select(
                    "cr-align",
                    &align_labels(),
                    self.align,
                    32.,
                    &p,
                    window,
                    cx,
                    |this: &mut Self| &mut this.menus,
                    Rc::new(|this: &mut Self, i, _, cx| {
                        this.align = i;
                        cx.notify();
                    }),
                    self.menus.open == Some("cr-align"),
                )
            });
            let pieces = select(
                "cr-piece",
                &piece_labels(),
                self.piece,
                32.,
                &p,
                window,
                cx,
                |this: &mut Self| &mut this.menus,
                Rc::new(|this: &mut Self, i, _, cx| {
                    this.piece = i;
                    cx.notify();
                }),
                self.menus.open == Some("cr-piece"),
            );
            let mut form = div()
                .flex()
                .flex_col()
                .child(field(L("What to seed", "Что раздавать"), what, &p))
                .child(field(L("Name", "Название"), name_box, &p))
                .child(field(
                    L(
                        "Trackers, one per line; an empty line starts the next tier",
                        "Трекеры по одному в строке; пустая строка начинает следующий уровень",
                    ),
                    trackers_box,
                    &p,
                ));
            form = match &self.errors.trackers {
                Some(e) => form.child(field_err(e.clone(), &p)),
                None => form.child(hint(
                    L(
                        "For a private tracker, use the announce URL from its rules. After posting, still download the .torrent from your post's page: it holds your personal key.",
                        "Для закрытого трекера укажите адрес анонса из его правил. После публикации всё равно скачайте .torrent со страницы своей раздачи: в нём ваш личный ключ.",
                    ),
                    &p,
                )),
            };
            let seeds_box = seeds_box.debug_selector(|| "cr-web-seeds".into());
            let private = self.private_now(cx);
            form = form
                .child(
                    div().mt(px(12.)).flex().child(
                        check(
                            "cr-private",
                            private,
                            false,
                            L(
                                "Private torrent: no DHT or peer exchange, tracker only",
                                "Закрытая раздача: без DHT и обмена пирами, только трекер",
                            ),
                            &p,
                        )
                        .debug_selector(|| "cr-private".into())
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.private = Some(!private);
                            cx.notify();
                        })),
                    ),
                )
                .child(
                    div()
                        .mt(px(8.))
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(
                            check(
                                "cr-seed",
                                self.seed,
                                false,
                                L(
                                    "Seed it right away from where the files are",
                                    "Сразу раздавать оттуда, где лежат файлы",
                                ),
                                &p,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.seed = !this.seed;
                                cx.notify();
                            })),
                        )
                        .children(net),
                )
                .child(
                    more_line("cr-more", self.more, &self.more_said(cx), &p).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.more = !this.more;
                            this.menus.close();
                            cx.notify();
                        }),
                    ),
                );
            if self.more {
                form = form
                    .child(
                        // Short of room (bigger text, Russian) the last select moves to a line
                        // of its own instead of running out of the card.
                        div()
                            .flex()
                            .flex_wrap()
                            .gap_x(px(12.))
                            .child(field(L("Format", "Формат"), formats, &p))
                            .child(field(L("Piece size", "Размер куска"), pieces, &p))
                            .when_some(align, |d, align| {
                                d.child(field(
                                    L("Align files to pieces", "Выравнивать файлы по кускам"),
                                    align,
                                    &p,
                                ))
                            }),
                    )
                    .child(field(
                        L(
                            "Web seeds: HTTP mirrors of the files, separated by spaces",
                            "Веб-сиды: HTTP-зеркала файлов через пробел",
                        ),
                        seeds_box,
                        &p,
                    ))
                    .children(self.errors.web_seeds.clone().map(|e| field_err(e, &p)))
                    .child(
                        div()
                            .flex()
                            .gap(px(12.))
                            .child(field(L("Comment", "Комментарий"), comment_box, &p).flex_1())
                            .child(field(L("Source", "Источник"), source_box, &p).w(px(170.))),
                    )
                    .child(
                        div().mt(px(12.)).flex().child(
                            check(
                                "cr-dotfiles",
                                self.ignore_dotfiles,
                                false,
                                L(
                                    "Leave out files and folders whose names start with a dot",
                                    "Не включать файлы и папки, чьё имя начинается с точки",
                                ),
                                &p,
                            )
                            .on_click(cx.listener(|this, _, _, cx| {
                                this.ignore_dotfiles = !this.ignore_dotfiles;
                                cx.notify();
                            })),
                        ),
                    );
            }
            if busy {
                let text = match self.progress {
                    Some((done, total)) => {
                        let share = percent(done as f64 / total.max(1) as f64);
                        let total = bytes(total);
                        match lang() {
                            Lang::En => format!("Hashing: {share} of {total}"),
                            Lang::Ru => format!("Считаем хеши: {share} из {total}"),
                        }
                    }
                    None => L("Getting ready…", "Готовимся…").to_owned(),
                };
                form = form.child(wait("cr-spin", text, &p));
            }
            if let Some(e) = &self.errors.form {
                form = form.child(div().mt(px(12.)).child(note(false, e.clone(), &p)));
            }
            form.into_any_element()
        };

        let footer = if let Some(done) = &self.done {
            let sum = {
                let pieces = count(
                    done.pieces as u64,
                    ["piece", "pieces"],
                    ["кусок", "куска", "кусков"],
                );
                let size = bytes(done.piece_length);
                match lang() {
                    Lang::En => format!("Done: {pieces} of {size}"),
                    Lang::Ru => format!("Готово: {pieces} по {size}"),
                }
            };
            let file = done.file.clone();
            vec![
                div()
                    .flex_1()
                    .text_size(theme::fs(13.))
                    .text_color(p.text_2)
                    .child(sum)
                    .into_any_element(),
                btn(
                    "cr-show",
                    Btn::Ghost,
                    Size::Md,
                    Some(glyph::FOLDER_OPEN),
                    L("Show file", "Показать файл"),
                    false,
                    &p,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let file = file.clone();
                    this.model.update(cx, |m, cx| {
                        let call = m.backend().reveal(&file);
                        m.act(
                            L("Couldn't open the folder", "Не удалось открыть папку"),
                            call,
                            cx,
                        )
                        .detach();
                    });
                }))
                .into_any_element(),
                btn(
                    "cr-close",
                    Btn::Primary,
                    Size::Md,
                    None,
                    L("Close", "Закрыть"),
                    false,
                    &p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.model.update(cx, |m, cx| m.open_create(false, cx));
                }))
                .into_any_element(),
            ]
        } else {
            vec![
                btn(
                    "cr-cancel",
                    Btn::Ghost,
                    Size::Md,
                    None,
                    if busy {
                        L("Stop", "Остановить")
                    } else {
                        L("Cancel", "Отмена")
                    },
                    false,
                    &p,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    if busy {
                        // The hashing stops at its next block; `submit` sees "cancelled".
                        this.model.update(cx, |m, cx| {
                            let call = m.backend().cancel_create();
                            m.act(
                                L(
                                    "Couldn't stop the creation",
                                    "Не удалось остановить создание",
                                ),
                                call,
                                cx,
                            )
                            .detach();
                        });
                    } else {
                        this.model.update(cx, |m, cx| m.open_create(false, cx));
                    }
                }))
                .into_any_element(),
                btn(
                    "cr-go",
                    Btn::Primary,
                    Size::Lg,
                    Some(glyph::CREATE),
                    if busy {
                        L("Creating…", "Создаём…")
                    } else {
                        L("Create .torrent", "Создать .torrent")
                    },
                    busy,
                    &p,
                )
                .debug_selector(|| "cr-go".into())
                .when(!busy, |b| {
                    b.on_click(cx.listener(|this, _, _, cx| this.submit(cx)))
                })
                .into_any_element(),
            ]
        };

        let scroll_body = div()
            .relative()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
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

        dialog(
            Frame {
                id: "create",
                width: 620.,
                title: L("Create .torrent", "Создать .torrent").into(),
                sub: Some(
                    L(
                        "From your own file or folder, for example for a new release on a tracker.",
                        "Из своего файла или папки, например для новой раздачи на трекере.",
                    )
                    .into(),
                ),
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
        )
    }
}

#[cfg(test)]
mod tests {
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
    fn tracker_tiers_split_on_empty_lines() {
        let (list, tiers) = trackers_with_tiers("\n http://a/1 \nudp://b:1\n\n\n http://c/3\n\n");
        assert_eq!(list, ["http://a/1", "udp://b:1", "http://c/3"]);
        assert_eq!(tiers, [0, 0, 1]);
        assert_eq!(trackers_with_tiers(""), (vec![], vec![]));
    }
}
