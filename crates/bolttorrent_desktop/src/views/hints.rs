//! The hints of the first start («Вид и подсказки», round 13): the bar over Air's list while no
//! adapter was ever chosen (`AppModel::needs_adapter`), and the line with the download folder
//! over the empty Intake, with the offer to bring qBittorrent's torrents over when there are
//! some on this computer. Both looks draw them, each with its own button and at its own size
//! (`dense`: Classic); the texts and what the buttons do live here.

use gpui_kit::{
    AnyElement, App, AsyncApp, Div, Entity, FontWeight, InteractiveElement as _,
    ParentElement as _, PathPromptOptions, SharedString, Stateful, Styled as _, div,
    prelude::FluentBuilder as _, px,
};

use crate::{
    format::bytes,
    i18n::{L, Lang, count, lang},
    model::AppModel,
    theme::{self, Palette},
};

/// Under this height of the window the empty lists leave out their picture: with a hint over
/// them the words and the buttons would not fit.
pub const SHORT_WINDOW: f32 = 720.;

/// The bar's words.
pub fn adapter_text() -> &'static str {
    L(
        "VPN seeding (Air) needs an adapter: without one it won't start",
        "Раздаче через VPN (Эфиру) нужен адаптер: без него она не начнётся",
    )
}

/// The bar's button.
pub fn adapter_button() -> &'static str {
    L("Choose adapter", "Выбрать адаптер")
}

/// «Качаем в D:\Downloads · свободно 412 ГБ»: the words before it, the folder, and its disk's free space once known.
pub fn folder_text(folder: &str, free: Option<u64>) -> (String, String, Option<String>) {
    let (before, room) = match lang() {
        Lang::En => ("Downloading to", "free"),
        Lang::Ru => ("Качаем в", "свободно"),
    };
    (
        before.to_owned(),
        folder.to_owned(),
        free.map(|b| format!("{room} {}", bytes(b))),
    )
}

/// The line's button.
pub fn folder_button() -> &'static str {
    L("Change", "Изменить")
}

/// The folder new downloads go to: the app's own setting, else the engine's save path.
pub fn download_folder(m: &AppModel) -> Option<String> {
    m.app
        .as_ref()
        .map(|a| a.download_dir.clone())
        .filter(|f| !f.trim().is_empty())
        .or_else(|| {
            m.snap
                .as_deref()
                .and_then(|s| s.settings.adding.save_path.as_ref())
                .map(|f| f.display().to_string())
                .filter(|f| !f.trim().is_empty())
        })
}

/// The card both hints sit in: an icon, the words, the button on the right. `ring`: the bar
/// about the adapter is outlined in the accent, the folder line has a hairline.
fn card(id: &'static str, ring: bool, dense: bool, p: &Palette) -> Stateful<Div> {
    div()
        .id(id)
        .flex_shrink_0()
        .w_full()
        .min_w_0()
        .flex()
        .items_center()
        .gap(px(if dense { 8. } else { 10. }))
        .when(dense, |d| {
            d.min_h(px(44.)).px(px(12.)).py(px(6.)).rounded(theme::r(8.))
        })
        .when(!dense, |d| {
            d.min_h(px(54.)).px(px(14.)).py(px(10.)).rounded(theme::r(12.))
        })
        .bg(if p.dark { p.raise } else { p.bg_2 })
        .map(|d| {
            if ring {
                d.border(px(1.5)).border_color(p.k)
            } else {
                d.border_1().border_color(p.line_2)
            }
        })
        .text_size(theme::fs(if dense { 12.5 } else { 13. }))
        .text_color(p.text)
}

/// The bar over Air's list: «Раздаче через VPN нужен адаптер…» and the look's button, which opens
/// Settings → Network on the adapter's row (`AppModel::pick_adapter`).
pub fn adapter_bar(button: AnyElement, dense: bool, p: &Palette) -> Stateful<Div> {
    card("air-need-adapter", true, dense, p)
        .child(
            div()
                .flex_shrink_0()
                .text_color(p.k)
                .child(theme::svg_icon_inherit("plug", 16.)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .line_height(theme::fs(if dense { 16. } else { 17. }))
                .child(adapter_text()),
        )
        .child(button)
}

/// The line over the empty Intake: where downloads go and how much room is left, and the
/// look's «Изменить» (`pick_download_dir`).
pub fn folder_line(
    folder: &str,
    free: Option<u64>,
    button: AnyElement,
    dense: bool,
    p: &Palette,
) -> Stateful<Div> {
    let (before, path, room) = folder_text(folder, free);
    card("intake-folder-line", false, dense, p)
        .child(
            div()
                .flex_shrink_0()
                .text_color(p.text_2)
                .child(theme::svg_icon_inherit("folder", 16.)),
        )
        .child(
            div()
                .flex_1()
                .min_w_0()
                .flex()
                .items_center()
                .gap(px(5.))
                .whitespace_nowrap()
                .overflow_hidden()
                .child(div().flex_shrink_0().text_color(p.text_2).child(before))
                .child(
                    div()
                        .min_w_0()
                        .truncate()
                        .font_weight(FontWeight::SEMIBOLD)
                        .child(SharedString::from(path)),
                )
                .when_some(room, |d, room| {
                    d.child(div().flex_shrink_0().text_color(p.text_3).child("·"))
                        .child(div().flex_shrink_0().text_color(p.text_2).child(room))
                }),
        )
        .child(button)
}

/// «Из qBittorrent можно перенести 87 раздач».
pub fn qb_text(n: usize) -> String {
    let n = count(
        n as u64,
        ["torrent", "torrents"],
        ["раздачу", "раздачи", "раздач"],
    );
    match lang() {
        Lang::En => format!("{n} can be brought over from qBittorrent"),
        Lang::Ru => format!("Из\u{a0}qBittorrent можно перенести {n}"),
    }
}

/// The line's button.
pub fn qb_button() -> &'static str {
    L("Bring over…", "Перенести…")
}

/// The line under the folder's while a qBittorrent on this computer has torrents that are not
/// here; the look's button opens the row in Settings that does it (`AppModel::open_qb_import`).
pub fn qb_line(n: usize, button: AnyElement, dense: bool, p: &Palette) -> Stateful<Div> {
    card("intake-qb-line", false, dense, p)
        .child(
            div()
                .flex_shrink_0()
                .text_color(p.text_2)
                .child(theme::svg_icon_inherit("log-in", 16.)),
        )
        .child(div().flex_1().min_w_0().truncate().child(qb_text(n)))
        .child(button)
}

/// «Изменить»: the folder picker Settings uses; the folder chosen is saved with «Отменить»
/// in the toast (`AppModel::set_download_dir`).
pub fn pick_download_dir(model: Entity<AppModel>, cx: &mut App) {
    let rx = crate::pick::paths(PathPromptOptions {
        files: false,
        directories: true,
        multiple: false,
        prompt: None,
    }, cx);
    cx.spawn(async move |cx: &mut AsyncApp| {
        let picked = match rx.await {
            Ok(Ok(Some(paths))) => paths.into_iter().next(),
            Ok(Err(e)) => {
                model.update(cx, |m, cx| {
                    m.failed(
                        L(
                            "Couldn't open the folder picker",
                            "Не удалось открыть выбор папки",
                        ),
                        &e,
                        cx,
                    )
                });
                None
            }
            _ => None,
        };
        if let Some(path) = picked {
            let folder = path.to_string_lossy().into_owned();
            model.update(cx, |m, cx| m.set_download_dir(folder, cx));
        }
    })
    .detach();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_line_says_where_and_how_much_room() {
        let _lang = crate::i18n::TEST_LOCK.lock();
        crate::i18n::set_lang(Lang::Ru);
        let (a, b, c) = folder_text("D:\\Downloads", Some(412 * (1 << 30)));
        assert_eq!((a.as_str(), b.as_str()), ("Качаем в", "D:\\Downloads"));
        assert_eq!(c.as_deref(), Some("свободно 412\u{a0}ГБ"));
        assert_eq!(folder_text("D:\\Downloads", None).2, None);
        assert_eq!(
            adapter_text(),
            "Раздаче через VPN (Эфиру) нужен адаптер: без него она не начнётся"
        );
        assert_eq!(qb_text(1), "Из\u{a0}qBittorrent можно перенести 1 раздачу");
        assert_eq!(qb_text(87), "Из\u{a0}qBittorrent можно перенести 87 раздач");
        crate::i18n::set_lang(Lang::En);
    }
}
