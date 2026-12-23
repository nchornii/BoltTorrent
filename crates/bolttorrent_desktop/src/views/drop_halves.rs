//! Two halves while files are dragged over the window (round 14, idea 3): «Скачать» on the left,
//! «Раздать свои файлы» on the right, over everything under the title bar (under the toolbar in
//! Classic). The half under the pointer takes the drop, whatever tab is open, and the pointer is
//! always over one of them: a drop on the title bar belongs to the half under it.
//!
//! While seeding through a VPN is off (`AppModel::air_on`) there is nothing to choose: one area
//! takes the drop, adding a .torrent and making one of a folder or of files. One area it is too
//! over the dialogs that take what is dropped on them: the add dialog and «Создать .torrent».
//!
//! A .torrent goes either way. A folder or files of one's own can only be seeded: the left half
//! is dim, and letting go there only says so.
//!
//! Text dragged from another program (a magnet link from a browser) never gets here: GPUI tells
//! the window only of dragged files.

use std::path::{Path, PathBuf};

use gpui_kit::{
    AnyElement, App, Div, Entity, ExternalPaths, FontWeight, InteractiveElement as _,
    IntoElement as _, ParentElement as _, Pixels, Stateful, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::theme::Words as _;
use crate::{
    api::{Kind, Source},
    format::bytes,
    i18n::{L, Lf, count},
    model::{AppModel, ToastTone, source_of},
    motion,
    prefs::Look,
    theme::{self, Palette, size as sz},
    views::{classic, dialogs::quick, hints},
};

/// Between the halves, and around them.
const GAP: f32 = 14.;
const PAD: f32 = 16.;

/// What is dragged, as far as the halves care.
#[derive(Clone, Debug, PartialEq)]
pub enum FileDrag {
    /// .torrent files; what else was dragged with them is left out.
    Torrents(Vec<Source>),
    /// A folder to seed; `more`: others dragged with it (a torrent is made of one).
    Folder { path: String, more: bool },
    /// A file to seed, as above.
    File { path: String, more: bool },
}

/// What the files are dragged over.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Over {
    /// The window itself, with no dialog in it.
    Window,
    /// The add dialog; `list`: something is in it already, and these join it.
    Add { kind: Kind, list: bool },
    /// «Создать .torrent».
    Create,
    /// A dialog that is about something else: it shows nothing.
    Other,
}

impl Over {
    pub fn of(m: &AppModel) -> Self {
        if !m.modal_open() {
            return Over::Window;
        }
        if m.win.locked || m.picking_look || m.palette_open || m.remote_on_top() {
            return Over::Other;
        }
        match &m.gate {
            Some(g) => Over::Add { kind: g.kind, list: g.source.is_some() },
            None if m.create_open => Over::Create,
            None => Over::Other,
        }
    }
}

impl FileDrag {
    pub fn of(paths: &ExternalPaths) -> Self {
        Self::read(paths.paths(), Path::is_dir)
    }

    fn read(paths: &[PathBuf], is_dir: impl Fn(&Path) -> bool) -> Self {
        let torrents: Vec<Source> = paths
            .iter()
            // A folder may be called anything, "x.torrent" too.
            .filter(|p| !is_dir(p))
            .filter_map(|p| source_of(&p.to_string_lossy()))
            .collect();
        if !torrents.is_empty() {
            return FileDrag::Torrents(torrents);
        }
        let more = paths.len() > 1;
        let first = paths.first().map(PathBuf::as_path).unwrap_or(Path::new(""));
        let path = first.to_string_lossy().into_owned();
        if is_dir(first) {
            FileDrag::Folder { path, more }
        } else {
            FileDrag::File { path, more }
        }
    }

    /// How many torrents, when there are several.
    fn several(&self) -> Option<u64> {
        match self {
            FileDrag::Torrents(list) if list.len() > 1 => Some(list.len() as u64),
            _ => None,
        }
    }

    /// Whether the left half takes it.
    fn downloads(&self) -> bool {
        matches!(self, FileDrag::Torrents(_))
    }

    /// Let go over a half; with Air off, over the one area.
    pub fn drop_on(self, left: bool, m: &mut AppModel, cx: &mut gpui_kit::Context<AppModel>) {
        let left = if m.air_on() { left } else { self.downloads() };
        match self {
            FileDrag::Torrents(list) => {
                let kind = if left { Kind::Intake } else { Kind::Air };
                m.receive_as(kind, list, cx);
            }
            own if left => {
                let text = format!("{}{stop}{}", own.refusal(), can_download(), stop = crate::i18n::stop());
                m.say(text, ToastTone::Info, cx);
            }
            own => own.share(m, cx),
        }
    }

    /// One's own folder or file, into «Создать .torrent».
    pub fn share(self, m: &mut AppModel, cx: &mut gpui_kit::Context<AppModel>) {
        let (FileDrag::Folder { path, more } | FileDrag::File { path, more }) = self else { return };
        if more {
            let name = Path::new(&path)
                .file_name()
                .map_or_else(|| path.clone(), |n| n.to_string_lossy().into_owned());
            let text = Lf!(
                "A torrent is made of one file or folder: took “{name}”",
                "Торрент делается из одного файла или папки: взяли «{name}»",
            );
            m.say(text, ToastTone::Info, cx);
        }
        m.open_create_from(path, cx);
    }

    /// Whether it is something to make a torrent of.
    pub fn is_own(&self) -> bool {
        !self.downloads()
    }

    /// What the dim half is headed with.
    fn refusal(&self) -> &'static str {
        if matches!(self, FileDrag::Folder { .. }) {
            L("A folder can't be downloaded", "Папку не скачать")
        } else {
            L("This file can't be downloaded", "Этот файл не скачать")
        }
    }
}

fn can_download() -> &'static str {
    L(
        "Only a .torrent file or a magnet link can",
        "Скачать можно .torrent-файл или magnet-ссылку",
    )
}

/// Whether `x` is over the left half of a window this wide.
pub fn is_left(x: Pixels, width: Pixels) -> bool {
    x.as_f32() < width.as_f32() / 2.
}

/// The drag over the window now, if there is one.
#[derive(Default)]
pub struct DropHalves {
    drag: Option<(Vec<PathBuf>, FileDrag)>,
    left: bool,
    presence: motion::Presence,
}

impl DropHalves {
    /// Files over a half. True when that changes what is drawn.
    pub fn over(&mut self, paths: &ExternalPaths, left: bool) -> bool {
        let known = self
            .drag
            .as_ref()
            .is_some_and(|(p, _)| p.as_slice() == paths.paths());
        let same = known && self.left == left;
        if !known {
            // The disk is asked once, as the files come in: is it a folder.
            self.drag = Some((paths.paths().to_vec(), FileDrag::of(paths)));
        }
        self.left = left;
        !same
    }

    /// What these files are, let go: read when they came in. The halves go.
    pub fn let_go(&mut self, paths: &ExternalPaths) -> FileDrag {
        match std::mem::take(self).drag {
            Some((p, drag)) if p.as_slice() == paths.paths() => drag,
            _ => FileDrag::of(paths),
        }
    }

    /// The files are gone: the halves go at once.
    pub fn clear(&mut self) {
        if self.drag.is_some() {
            *self = Self::default();
        }
    }

    /// The layer over the window while files are dragged: it takes the drop wherever the pointer
    /// is (the caller adds `on_drop`).
    pub fn render(
        &mut self,
        model: &Entity<AppModel>,
        over: Over,
        look: Look,
        window: &mut Window,
        cx: &mut App,
    ) -> Option<Stateful<Div>> {
        let (_, drag) = self.drag.as_ref()?;
        let layer = div()
            .id("drop-layer")
            .cover()
            .occlude();
        if over == Over::Other {
            return Some(layer);
        }
        let (drag, left) = (drag.clone(), self.left);
        let v = self
            .presence
            .tick(true, motion::HOVER, motion::HOVER, window, cx)
            .unwrap_or(1.);
        let p = theme::colors(cx);
        let (top, bottom) = match look {
            Look::Tablo => (sz::title_bar(), sz::status_bar()),
            Look::Classic => (classic::title_h() + classic::tool_h(), classic::status_h()),
        };
        let areas = if over == Over::Window && model.read(cx).air_on() {
            let vpn = model
                .read(cx)
                .adapter_name()
                .unwrap_or_else(|| "VPN".to_owned());
            vec![
                download_half(&drag, left, model, &p, cx),
                seed_half(&drag, !left, &vpn, &p),
            ]
        } else {
            vec![whole(&drag, over, model, &p, cx)]
        };
        Some(
            layer.child(
                div()
                    .absolute()
                    .left_0()
                    .right_0()
                    .top(px(top))
                    .bottom(px(bottom))
                    .flex()
                    .gap(px(GAP))
                    .p(px(PAD))
                    .bg(p.smoke)
                    .opacity(v)
                    .children(areas),
            ),
        )
    }
}

#[derive(Clone, Copy, PartialEq)]
enum State {
    Idle,
    /// Under the pointer.
    On,
    /// Takes nothing of this drag.
    Off,
}

fn download_half(
    drag: &FileDrag,
    on: bool,
    model: &Entity<AppModel>,
    p: &Palette,
    cx: &mut App,
) -> AnyElement {
    if !drag.downloads() {
        return half(
            "drop-left",
            State::Off,
            "inbox",
            drag.refusal(),
            can_download(),
            None,
            p,
        );
    }
    let title = match drag.several() {
        Some(n) => said_count(n, "Download", "Скачать"),
        None => L("Download", "Скачать").to_owned(),
    };
    half(
        "drop-left",
        if on { State::On } else { State::Idle },
        "inbox",
        &title,
        L(
            "Over the regular internet, not the VPN",
            "Через обычный интернет, не через VPN",
        ),
        folder_note(model, cx),
        p,
    )
}

/// Where downloads go and how much room is left there.
fn folder_note(model: &Entity<AppModel>, cx: &mut App) -> Option<(&'static str, String)> {
    let folder = hints::download_folder(model.read(cx))?;
    let free = model.update(cx, |m, cx| m.free_space_of(&folder, cx));
    let room = match free {
        None => String::new(),
        Some(b) => Lf!(" · {size} free", " · свободно {size}", size = bytes(b)),
    };
    Some(("folder", format!("{folder}{room}")))
}

/// «Скачать 5 торрентов».
fn said_count(n: u64, en: &str, ru: &str) -> String {
    let torrents = count(n, ["torrent", "torrents"], ["торрент", "торрента", "торрентов"]);
    format!("{} {torrents}", L(en, ru))
}

/// The one area of a window without Air, and over a dialog: what is dragged says what happens
/// to it.
fn whole(
    drag: &FileDrag,
    over: Over,
    model: &Entity<AppModel>,
    p: &Palette,
    cx: &mut App,
) -> AnyElement {
    if drag.is_own() && matches!(over, Over::Add { .. }) {
        return half("drop-whole", State::Off, "inbox", drag.refusal(), can_download(), None, p);
    }
    let stays = L("The files stay where they are", "Файлы останутся на месте");
    let own = |title: &str| {
        let text = L(
            "You get a link for a friend, or a .torrent for a tracker",
            "Получится ссылка для друга или .torrent для трекера",
        );
        half("drop-whole", State::On, "file-plus", title, &format!("{text}{stop}{stays}", stop = crate::i18n::stop()), None, p)
    };
    match drag {
        FileDrag::Folder { .. } => own(L("Share this folder", "Поделиться этой папкой")),
        FileDrag::File { .. } => own(L("Share this file", "Поделиться этим файлом")),
        FileDrag::Torrents(_) => {
            let several = drag.several();
            let title = match several {
                Some(n) => said_count(n, "Add", "Добавить"),
                None => L("Add torrent", "Добавить торрент").to_owned(),
            };
            let (text, note) = match over {
                Over::Add { kind: Kind::Air, list: true } => {
                    (L("Comes up right after this one", "Спросим сразу после этого"), None)
                }
                Over::Add { kind: Kind::Air, list: false } => (
                    L("Let go, and show where the files are", "Отпустите и укажите, где лежат файлы"),
                    None,
                ),
                Over::Add { list: true, .. } => {
                    (L("Into the list of this window", "В список этого окна"), None)
                }
                _ if quick::skips_dialog(model.read(cx), Kind::Intake) && over == Over::Window => (
                    L("Let go, and the download starts", "Отпустите, и загрузка начнётся"),
                    folder_note(model, cx),
                ),
                _ => (
                    L(
                        "Let go, and choose what to download and where",
                        "Отпустите и выберите, что скачать и куда",
                    ),
                    folder_note(model, cx),
                ),
            };
            half("drop-whole", State::On, "inbox", &title, text, note, p)
        }
    }
}

fn seed_half(drag: &FileDrag, on: bool, vpn: &str, p: &Palette) -> AnyElement {
    let text = match drag {
        FileDrag::Torrents(list) if list.len() > 1 => Lf!(
            "Through {vpn}. We'll ask which folder the files of each are in",
            "Через {vpn}. О каждом спросим, в какой папке лежат его файлы",
        ),
        FileDrag::Torrents(_) => Lf!(
            "Through {vpn}. We'll ask which folder this torrent's files are in",
            "Через {vpn}. Спросим, в какой папке лежат файлы этого торрента",
        ),
        FileDrag::Folder { .. } => Lf!(
            "We'll make a .torrent of this folder and seed it through {vpn}",
            "Сделаем .torrent из этой папки и раздадим через {vpn}",
        ),
        FileDrag::File { .. } => Lf!(
            "We'll make a .torrent of this file and seed it through {vpn}",
            "Сделаем .torrent из этого файла и раздадим через {vpn}",
        ),
    };
    half(
        "drop-right",
        if on { State::On } else { State::Idle },
        "radio-tower",
        L("Seed your own files", "Раздать свои файлы"),
        &text,
        Some((
            "shield-check",
            L("only through the VPN adapter", "только через адаптер VPN").to_owned(),
        )),
        p,
    )
}

fn half(
    name: &'static str,
    state: State,
    icon: &str,
    title: &str,
    text: &str,
    note: Option<(&'static str, String)>,
    p: &Palette,
) -> AnyElement {
    let on = state == State::On;
    let off = state == State::Off;
    // Opaque: the list or a dialog lies under it.
    let picked = theme::picked_over(p, p.bg_2);
    let circle = div()
        .flex_shrink_0()
        .size(px(60.))
        .rounded_full()
        .middle()
        .map(|d| match state {
            State::On => d.bg(p.k),
            State::Idle => d.bg(p.raise_2),
            State::Off => d.border_2().border_color(p.line_2),
        })
        .child(theme::svg_icon_as(
            icon,
            24.,
            match state {
                State::On => p.k_ink,
                State::Idle => p.text,
                State::Off => p.text_3,
            },
            on,
        ));
    div()
        .debug_selector(move || name.into())
        .rest()
        .col()
        .items_center()
        .justify_center()
        .gap(px(10.))
        .p(px(24.))
        .rounded(theme::r(18.))
        .border_2()
        .border_color(if on { picked } else { p.line_2 })
        .bg(if on { picked } else { p.bg_2 })
        .text_center()
        .child(circle)
        .child(
            div()
                .max_w_full()
                .text(22., 28.)
                .font_weight(FontWeight::SEMIBOLD)
                // Dim by its words, not by its ground: what lies under must not show through.
                .text_color(if off { p.text_3 } else { p.text })
                .child(title.to_owned()),
        )
        .child(
            div()
                // 340 at the usual text size, and as much more as the text is bigger.
                .max_w(theme::fs(13.) * (340. / 13.))
                .text(13., 19.)
                .text_color(if off { p.text_3 } else { p.text_2 })
                .child(text.to_owned()),
        )
        .children(note.map(|(icon, words)| {
            div()
                .max_w_full()
                .row(6.)
                .text_size(theme::fs(12.))
                .text_color(p.text_3)
                .child(theme::svg_icon(icon, 12., p.text_3))
                .child(div().min_w_0().truncate().child(words))
        }))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(paths: &[&str]) -> FileDrag {
        let paths: Vec<PathBuf> = paths.iter().map(PathBuf::from).collect();
        // A name without a dot, or one that says so, is a folder here.
        FileDrag::read(&paths, |p| {
            p.extension().is_none() || p.to_string_lossy().contains("folder")
        })
    }

    #[test]
    fn a_torrent_among_other_things_is_what_counts() {
        let file = |s: &str| Source::File(s.into());
        assert_eq!(
            read(&["D:\\a.txt", "D:\\b.torrent", "D:\\Photos", "D:\\c.TORRENT"]),
            FileDrag::Torrents(vec![file("D:\\b.torrent"), file("D:\\c.TORRENT")])
        );
    }

    #[test]
    fn a_folder_and_files_can_only_be_seeded() {
        let d = read(&["D:\\Photos"]);
        assert_eq!(
            d,
            FileDrag::Folder {
                path: "D:\\Photos".into(),
                more: false
            }
        );
        assert!(!d.downloads());
        assert_eq!(
            read(&["D:\\a.iso", "D:\\b.iso"]),
            FileDrag::File {
                path: "D:\\a.iso".into(),
                more: true
            }
        );
        // A folder with such a name is still a folder.
        assert!(matches!(
            read(&["D:\\folder.torrent"]),
            FileDrag::Folder { .. }
        ));
    }

    #[test]
    fn the_window_is_split_in_its_middle() {
        assert!(is_left(px(479.), px(960.)));
        assert!(!is_left(px(480.), px(960.)));
    }
}
