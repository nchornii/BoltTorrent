//! Where a download goes: the card with the folder, and what the disk says of it
//! (`Backend::look_at_dir`): whether the ticked files fit, how much is missing, a drive that is
//! away, a folder nothing can be written to.

use std::collections::HashMap;

use gpui_kit::{
    AsyncApp, Context, Div, FontWeight, InteractiveElement as _, ParentElement as _, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, WeakEntity, canvas, div,
    prelude::FluentBuilder as _, px,
};

use super::{GateView, opts};
use crate::{
    api::{DirLook, Kind, dir_look::drive_of},
    format::bytes,
    i18n::{L, Lf},
    theme::{self, KeyStop as _, Palette, glyph},
    views::dialogs::tip,
};

/// What is known of the chosen folder.
#[derive(Default)]
pub(super) struct Place {
    /// The folder the last question was about, its number, and the answer once it came.
    of: String,
    req: u64,
    look: Option<DirLook>,
    /// Whether files can be made in the folders chosen while the dialog stands: each is tried once.
    tried: HashMap<String, bool>,
    /// «Освободить место» lies over the dialog.
    clearing: bool,
}

/// How a line about the folder reads.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Tone {
    Calm,
    /// It goes in, but something follows from it.
    Mind,
    /// It does not go in there.
    Bad,
}

const GB: u64 = 1024 * 1024 * 1024;

impl GateView {
    /// Asks the disk about the folder: when it changes, and when the window comes to the front
    /// again (something may have been deleted meanwhile).
    pub(super) fn look_at_folder(&mut self, cx: &mut Context<Self>) {
        let place = &mut self.place;
        place.req += 1;
        if self.folder.is_empty() || self.kind == Kind::Air {
            (place.look, place.of) = (None, String::new());
            return;
        }
        if place.of != self.folder {
            place.look = None;
            place.of.clone_from(&self.folder);
        }
        let (req, folder) = (place.req, self.folder.clone());
        let probe = !place.tried.contains_key(&folder);
        let call = self.model.read(cx).backend().look_at_dir(&folder, probe);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let answer = call.await;
            let _ = this.update(cx, |this, cx| {
                let place = &mut this.place;
                let Ok(mut look) = answer else { return };
                if let Some(can) = look.writable {
                    place.tried.insert(folder.clone(), can);
                }
                if place.req == req {
                    look.writable = place.tried.get(&folder).copied();
                    place.look = Some(look);
                    cx.notify();
                }
            });
        })
        .detach();
    }

    /// Back from «Освободить место»: there may be room now.
    pub(super) fn after_space(&mut self, cx: &mut Context<Self>) {
        let open = self.model.read(cx).space_open;
        if std::mem::replace(&mut self.place.clearing, open) && !open {
            self.look_at_folder(cx);
        }
    }

    /// A new opening tries each folder anew.
    pub(super) fn forget_folders(&mut self) {
        let req = self.place.req + 1;
        self.place = Place { req, ..Place::default() };
    }

    /// Nothing can be put there: «Скачать» waits for another folder.
    pub(super) fn folder_refuses(&self) -> bool {
        self.kind == Kind::Intake
            && self.place.look.is_some_and(|l| !l.drive || l.writable == Some(false))
    }

    /// What the ticked files still take on the disk: files that lie there already take no more.
    pub(super) fn still_needed(&self, cx: &Context<Self>) -> Option<u64> {
        if self.is_list() {
            return Some(self.weight_of_list(cx)).filter(|b| *b > 0);
        }
        self.one.preview.as_ref()?;
        let ticked = self.one.listed.files.iter().filter(|f| self.one.sel.contains(&f.index));
        Some(ticked.map(|f| f.length.saturating_sub(self.size_there(f.index).unwrap_or(0))).sum())
    }

    /// How much too little is free for them.
    pub(super) fn missing_room(&self, cx: &Context<Self>) -> Option<u64> {
        let free = self.place.look?.free?;
        self.still_needed(cx)?.checked_sub(free).filter(|m| *m > 0)
    }

    /// The line under the folder.
    pub(super) fn folder_says(&self, cx: &Context<Self>) -> (Tone, String) {
        let Some(look) = self.place.look else {
            // Held for the answer, which mostly comes at once.
            return (Tone::Calm, "\u{a0}".to_owned());
        };
        let app = self.model.read(cx).app.as_ref();
        let keep = app.filter(|a| a.disk_guard).map(|a| u64::from(a.disk_guard_min_gb) * GB);
        let (tone, mut text) = says(&look, &self.folder, self.still_needed(cx), keep);
        // Why it is another folder than the usual one.
        if tone != Tone::Bad && self.folder_of_category(cx) {
            let of = Lf!("Folder of “{category}”", "Папка категории «{category}»", category = self.category);
            text = format!("{of} · {text}");
        }
        (tone, text)
    }

    /// The card: the folder, what the disk says of it, and the way to another one.
    pub(super) fn render_folder(&self, p: &Palette, cx: &mut Context<Self>) -> Stateful<Div> {
        let path = if self.folder.is_empty() {
            L("No folder chosen", "Папка не выбрана").to_owned()
        } else {
            self.folder.clone()
        };
        let spot = self.folders.card.clone();
        card("g-folder", path, self.folder_says(cx), self.offers_folders(cx), p)
            .child(
                canvas(move |b, _, _| spot.set(b), |_, _, _, _| {})
                    .absolute()
                    .top_0()
                    .left_0()
                    .size_full(),
            )
            .mb(px(8.))
            .on_click(cx.listener(|this, _, window, cx| this.press_folder(window, cx)))
    }

    /// The folder is there because of the category, not by hand.
    fn folder_of_category(&self, cx: &Context<Self>) -> bool {
        if self.by_hand || self.category.is_empty() {
            return false;
        }
        let m = self.model.read(cx);
        let auto = self.adding.auto_tmm;
        let usual = m.add_folder(auto);
        self.folder != usual
            && m.snap.as_deref().is_some_and(|s| {
                opts::folder_of(auto, &s.settings.categories, &self.category, &usual) == self.folder
            })
    }
}

/// The card of a folder things are saved to, in the add dialog and in a rule of RSS: its sign, the
/// path, `said` under it, and at the end the word that says what a press on the card does. `menu`:
/// it opens a menu of folders and not the system's dialog.
pub(crate) fn card(
    id: &'static str,
    path: String,
    (tone, said): (Tone, String),
    menu: bool,
    p: &Palette,
) -> Stateful<Div> {
    let (edge, icon, words) = match tone {
        Tone::Calm => (p.line_2, p.text_2, p.text_3),
        Tone::Mind => (p.line_2, p.text_2, p.amber),
        Tone::Bad => (p.red.opacity(0.55), p.red, p.red),
    };
    let (hover, press) = (p.raise, p.raise_2);
    let change = div()
        .flex_shrink_0()
        .h(px(28.))
        .px(px(10.))
        .rounded(theme::r(6.))
        .bg(p.raise_2)
        .flex()
        .items_center()
        .gap(px(6.))
        .text_size(theme::fs(12.))
        .line_height(theme::fs(12.))
        .font_weight(FontWeight::SEMIBOLD)
        .text_color(p.text)
        .child(if menu { L("Change", "Изменить") } else { L("Change…", "Изменить…") })
        .when(menu, |d| d.child(theme::icon(glyph::CHEVRON_DOWN, 12., p.text_2)));
    div()
        .id(id)
        .debug_selector(move || id.into())
        .relative()
        .key_stop()
        .cursor_pointer()
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(press))
        .flex()
        .items_center()
        .gap(px(12.))
        .px(px(12.))
        .py(px(10.))
        .rounded(theme::r(8.))
        .border_1()
        .border_color(edge)
        .child(theme::icon(glyph::FOLDER, 20., icon))
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .flex_col()
                .child(
                    div()
                        .id(SharedString::from(format!("{id}-path")))
                        .overflow_hidden()
                        .whitespace_nowrap()
                        // Both ends say something: the drive, and the folder itself.
                        .text_ellipsis_middle()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text)
                        .child(path.clone())
                        .tooltip(tip(path)),
                )
                .child(
                    div()
                        .text_size(theme::fs(12.))
                        .line_height(theme::fs(16.))
                        .font_features(theme::tnum())
                        .text_color(words)
                        .child(said),
                ),
        )
        .child(change)
}

/// The disk's word about `folder` for files that take `need` more bytes; downloads stop by
/// themselves when less than `keep` is free (Settings → Downloads).
pub(crate) fn says(look: &DirLook, folder: &str, need: Option<u64>, keep: Option<u64>) -> (Tone, String) {
    if !look.drive {
        return (Tone::Bad, away(folder));
    }
    if look.writable == Some(false) {
        let text = L(
            "Files can't be written to this folder. Choose another one.",
            "В эту папку нельзя записывать. Выберите другую.",
        );
        return (Tone::Bad, text.to_owned());
    }
    let new = L("The folder will be created", "Папку создадим");
    let Some(free) = look.free else {
        return (Tone::Calm, if look.there { "\u{a0}".to_owned() } else { new.to_owned() });
    };
    let left = need.map(|n| free.checked_sub(n).ok_or(n));
    let (tone, text) = match left {
        Some(Err(need)) => (
            Tone::Bad,
            Lf!(
                "{short} short: {need} needed, {free} free",
                "Не хватает {short}: нужно {need}, свободно {free}",
                short = bytes(need - free),
                need = bytes(need),
                free = bytes(free),
            ),
        ),
        Some(Ok(left)) if keep.is_some_and(|keep| left < keep) => (
            Tone::Mind,
            Lf!(
                "{left} will be left. Downloads pause when less than {keep} is free.",
                "Останется {left}. Когда свободно меньше {keep}, загрузки встают на паузу.",
                left = bytes(left),
                keep = bytes(keep.unwrap_or(0)),
            ),
        ),
        Some(Ok(_)) => (Tone::Calm, Lf!("{size} free, enough", "Свободно {size}, хватит", size = bytes(free))),
        None => (Tone::Calm, Lf!("{size} free", "Свободно {size}", size = bytes(free))),
    };
    if tone == Tone::Calm && !look.there {
        return (tone, format!("{text} · {}", crate::present::after_colon(new)));
    }
    (tone, text)
}

/// The drive of `folder` does not answer.
fn away(folder: &str) -> String {
    let drive = drive_of(folder.as_ref()).map(|d| d.display().to_string()).unwrap_or_default();
    let drive = drive.trim_end_matches(std::path::MAIN_SEPARATOR);
    match drive.starts_with("\\\\") || drive.is_empty() {
        true => L(
            "The network folder can't be reached. Choose another one.",
            "Сетевая папка недоступна. Выберите другую.",
        ).to_owned(),
        false => Lf!(
            "Drive {drive} isn't connected. Choose another folder.",
            "Диск {drive} не подключён. Выберите другую папку.",
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n::{Lang, TEST_LOCK, set_lang};

    #[test]
    fn the_disks_word_in_both_languages() {
        let _g = TEST_LOCK.lock();
        let ok = DirLook { drive: true, there: true, free: Some(12 * GB), writable: Some(true) };
        let line = |look: &DirLook, need: Option<u64>, keep: Option<u64>| {
            let (tone, text) = says(look, "E:\\Video", need, keep);
            (tone, text.replace('\u{a0}', " "))
        };
        set_lang(Lang::Ru);
        assert_eq!(line(&ok, None, None), (Tone::Calm, "Свободно 12,0 ГБ".into()));
        assert_eq!(line(&ok, Some(GB), Some(2 * GB)), (Tone::Calm, "Свободно 12,0 ГБ, хватит".into()));
        // To the last byte it still fits.
        assert_eq!(line(&ok, Some(12 * GB), None).0, Tone::Calm);
        let short = line(&ok, Some(21 * GB), Some(2 * GB));
        assert_eq!(short, (Tone::Bad, "Не хватает 9,0 ГБ: нужно 21,0 ГБ, свободно 12,0 ГБ".into()));
        let guarded = line(&ok, Some(11 * GB), Some(2 * GB));
        assert_eq!(guarded.0, Tone::Mind);
        assert!(guarded.1.starts_with("Останется 1,0 ГБ. Когда свободно меньше 2,0 ГБ"), "{guarded:?}");
        let new = DirLook { there: false, writable: None, ..ok };
        assert_eq!(line(&new, Some(GB), None).1, "Свободно 12,0 ГБ, хватит · папку создадим");
        let closed = DirLook { writable: Some(false), ..ok };
        assert_eq!(line(&closed, Some(GB), None).0, Tone::Bad);
        set_lang(Lang::En);
        assert_eq!(line(&ok, Some(21 * GB), None).1, "9.0 GB short: 21.0 GB needed, 12.0 GB free");
        assert_eq!(says(&DirLook::default(), "\\\\nas\\films", None, None).0, Tone::Bad);
        if cfg!(windows) {
            let gone = says(&DirLook::default(), "E:\\Video", Some(GB), None);
            assert_eq!(gone.1, "Drive E: isn't connected. Choose another folder.");
        }
    }
}
