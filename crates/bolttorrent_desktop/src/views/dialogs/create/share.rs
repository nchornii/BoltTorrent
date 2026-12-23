//! «Поделиться ссылкой»: one's own folder or file for a friend, not for a tracker. Pick it, press,
//! copy the magnet link. The .torrent is made in a folder of temporary files and is gone once the
//! engine has its own copy; whoever wants the file saves it from the last page.

use std::{path::PathBuf, time::Duration};

use gpui_kit::{
    AnyElement, App, AsyncApp, ClipboardItem, Context, Div, FontWeight, InteractiveElement as _,
    IntoElement as _, ParentElement as _, StatefulInteractiveElement as _, Styled as _, WeakEntity,
    div, prelude::FluentBuilder as _, px,
};

use super::CreateView;
use crate::views::after::After as _;
use crate::theme::Words as _;
use crate::{
    api::{CreateRequest, Created, Kind, NetworkSettings},
    format::bytes,
    i18n::{L, Lf, count},
    model::{AppModel, ToastAction, ToastTone},
    theme::{self, Palette, glyph},
    views::{
        details::ui,
        dialogs::{self, Btn, Size, btn, file_safe, input_frame, leaf, note},
        have,
    },
};

/// Whom the torrent is made for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) enum Way {
    /// A friend: a magnet link is all there is to it.
    #[default]
    Link,
    /// A tracker, with all it asks for.
    Tracker,
}

/// Where the .torrent of a shared folder is made.
fn temp_torrent(name: &str) -> PathBuf {
    let stamp = crate::model::unix_now();
    let file = format!("{}-{stamp}.torrent", file_safe(name));
    std::env::temp_dir().join("BoltTorrent").join(file)
}

impl CreateView {
    /// The way it opens: as last chosen, else the one of who has a VPN to seed through, which is
    /// for those who publish torrents.
    pub(super) fn first_way(&self, cx: &App) -> Way {
        let m = self.model.read(cx);
        match m.prefs.create_for_tracker {
            Some(true) => Way::Tracker,
            Some(false) => Way::Link,
            None if m.air_on() => Way::Tracker,
            None => Way::Link,
        }
    }

    fn choose_way(&mut self, way: Way, cx: &mut Context<Self>) {
        if self.way == way {
            return;
        }
        self.way = way;
        self.errors = Default::default();
        self.menus.close();
        self.model.update(cx, |m, cx| m.set_create_for_tracker(way == Way::Tracker, cx));
        cx.notify();
    }

    /// The switch over the form.
    pub(super) fn render_ways(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        let one = |id: &'static str, way: Way, label: &'static str, cx: &mut Context<Self>| {
            ui::seg_button(id, label, self.way == way, p)
                .debug_selector(move || id.into())
                .on_click(cx.listener(move |this, _, _, cx| this.choose_way(way, cx)))
        };
        ui::seg(p)
            .mt(px(6.))
            .child(one("cr-link", Way::Link, L("Share by link", "Поделиться ссылкой"), cx))
            .child(one("cr-tracker", Way::Tracker, L("For a tracker", "Для трекера"), cx))
    }

    /// Counts what was chosen: how many files, how much they weigh.
    pub(super) fn weigh(&mut self, cx: &mut Context<Self>) {
        self.weight = None;
        self.weighing += 1;
        if self.path.is_empty() {
            return;
        }
        let asked = self.weighing;
        let call = self.model.read(cx).backend().weigh(&self.path);
        cx.after_ok(call, move |this, weight, cx| {
            if this.weighing == asked {
                this.weight = Some(weight);
                cx.notify();
            }
        });
    }

    /// «12 файлов, 3,4 ГБ», under what was chosen.
    pub(super) fn weight_words(&self) -> Option<String> {
        let (n, size) = self.weight?;
        Some(match n {
            0 => L("There are no files in it", "В ней нет файлов").to_owned(),
            1 => bytes(size),
            n => {
                let files = count(n, ["file", "files"], ["файл", "файла", "файлов"]);
                format!("{files}{comma}{}", bytes(size), comma = crate::i18n::comma())
            }
        })
    }

    /// Under the box with what is shared.
    pub(super) fn render_share(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        let m = self.model.read(cx);
        let dht = m.snap.as_deref().is_none_or(|s| s.settings.intake_dht);
        let mut words = L(
            "You will get a link. Your friend opens it in any torrent app and downloads straight from this computer.",
            "Вы получите ссылку. Друг откроет её в\u{a0}любой торрент-программе и\u{a0}скачает файлы прямо с\u{a0}вашего компьютера.",
        )
        .to_owned();
        if m.air_on() {
            words.push_str(L(
                " Over the regular internet, not the VPN.",
                " Через обычный интернет, не через VPN.",
            ));
        }
        div()
            .child(
                div()
                    .mt(px(12.))
                    .text(13., 19.)
                    .text_color(p.text_2)
                    .child(words),
            )
            .when(!dht, |d| {
                let text = L(
                    "DHT is off, and without it nobody finds you by the link.",
                    "DHT выключен, а без него по ссылке вас никто не найдёт.",
                );
                let turn_on = btn("cr-dht", Btn::Ghost, Size::Sm, None, L("Turn on", "Включить"), false, p)
                    .on_click(cx.listener(|this, _, _, cx| this.turn_dht_on(cx)));
                d.child(div().mt(px(12.)).child(note(false, text, p).child(turn_on)))
            })
    }

    fn turn_dht_on(&mut self, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| {
            let Some(s) = m.engine_now() else { return };
            let net = NetworkSettings {
                dht: true,
                utp: s.intake_utp,
                lsd: s.intake_lsd,
                upnp: s.intake_upnp,
            };
            let call = m.backend().set_network(Kind::Intake, net);
            let what = L("Couldn't change the network settings", "Не удалось изменить настройки сети");
            m.act(what, call, cx).detach();
        });
    }

    /// «Создать ссылку».
    pub(super) fn submit_link(&mut self, cx: &mut Context<Self>) {
        if self.path.is_empty() {
            let text = L("Choose a folder or a file first", "Сначала выберите папку или файл");
            self.errors.path = Some(text.to_owned());
            cx.notify();
            return;
        }
        self.errors = Default::default();
        let name = leaf(&self.path).to_owned();
        let req = CreateRequest {
            path: self.path.clone(),
            output: temp_torrent(&name).display().to_string(),
            // Where a friend finds it: the DHT, which Air never asks for anybody.
            seed: Some(Kind::Intake),
            ..Default::default()
        };
        self.make(req, cx);
    }

    /// The torrent of the link way is made: the link of it, and the temporary file goes.
    pub(super) fn link_of(&mut self, mut done: Created, cx: &mut Context<Self>) {
        // Shared once before: the link of the one that is there is as good.
        let there = |e: &String| e.contains("already in the list");
        if done.seed_error.as_ref().is_some_and(there) {
            done.seed_error = None;
        }
        let (hash, file, name) = (done.info_hash.clone(), done.file.clone(), done.name.clone());
        let failed = done.seed_error.is_some();
        self.done = Some(done);
        cx.notify();
        if failed {
            // Its file is all there is of it: it stays, to be saved.
            return;
        }
        let (model, backend) = (self.model.clone(), self.model.read(cx).backend());
        let demo = backend.is_demo();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            // The one that is there may have been made for a tracker: its announce address, with the
            // person's own key in it, is not for a friend.
            let link = backend.friend_link(&hash).await;
            if !demo {
                cx.background_executor()
                    .spawn(async move { std::fs::remove_file(&file) })
                    .await
                    .ok();
            }
            let what = L("Couldn't make the magnet link", "Не удалось получить magnet-ссылку");
            let link = match link {
                Ok(link) => link,
                Err(e) => return model.update(cx, |m, cx| m.failed(what, &e, cx)),
            };
            let _ = this.update(cx, |this, cx| {
                this.link = Some(link.clone());
                cx.notify();
            });
            model.update(cx, |m, cx| {
                if !m.create_open {
                    m.toast(link_ready(&name), ToastTone::Ok, Some(12), Some(copy_action(link)), cx);
                }
            });
        })
        .detach();
    }

    pub(super) fn copy_link(&mut self, cx: &mut Context<Self>) {
        let Some(link) = self.link.clone() else { return };
        cx.write_to_clipboard(ClipboardItem::new_string(link));
        self.copied += 1;
        let copied = self.copied;
        cx.notify();
        cx.after_time(Duration::from_millis(1500), move |this, cx| {
            if this.copied == copied {
                this.copied = 0;
                cx.notify();
            }
        }).detach();
    }

    pub(super) fn show_made(&mut self, cx: &mut Context<Self>) {
        let Some(hash) = self.done.as_ref().map(|d| d.info_hash.clone()) else { return };
        self.model.update(cx, |m, cx| {
            m.open_create(false, cx);
            have::show(m, hash, cx);
        });
    }

    /// The last page: the link, and what has to be known about it.
    pub(super) fn render_link(&self, p: &Palette) -> AnyElement {
        let words = L(
            "Send it to your friend. The files come from this computer, so keep BoltTorrent running until they have them all.",
            "Отправьте её другу. Файлы скачиваются с этого компьютера, поэтому не закрывайте BoltTorrent, пока он не докачает.",
        );
        div()
            .child(
                input_frame(false, false, p)
                    .debug_selector(|| "cr-made-link".into())
                    .px(px(12.))
                    .py(px(10.))
                    .font_family(theme::font_mono())
                    .text_size(theme::fs(12.5))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis_middle()
                    .child(self.link.clone().unwrap_or_else(|| "…".to_owned())),
            )
            .child(
                div()
                    .mt(px(12.))
                    .text(13., 19.)
                    .text_color(p.text_2)
                    .child(words),
            )
            .into_any_element()
    }

    pub(super) fn copy_button(&self, primary: bool, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let done = self.copied > 0;
        let (icon, label) = if done {
            (glyph::CHECK, L("Copied", "Скопировано"))
        } else {
            (glyph::COPY, L("Copy the link", "Скопировать ссылку"))
        };
        let kind = if primary { Btn::Primary } else { Btn::Ghost };
        btn("cr-copy", kind, Size::Md, Some(icon), label, self.link.is_none(), p)
            .font_weight(FontWeight::SEMIBOLD)
            .when(self.link.is_some(), |b| {
                b.on_click(cx.listener(|this, _, _, cx| this.copy_link(cx)))
            })
            .into_any_element()
    }

    /// The .torrent of what was shared, for who wants the file.
    pub(super) fn save_made(&mut self, cx: &mut Context<Self>) {
        let Some(done) = &self.done else { return };
        dialogs::save_torrent_dialog(
            self.model.clone(),
            done.info_hash.clone(),
            &done.name,
            dialogs::downloads_dir(),
            false,
            cx,
        );
    }
}

fn link_ready(name: &str) -> String {
    Lf!("The link to “{name}” is ready", "Ссылка на «{name}» готова")
}

fn copy_action(link: String) -> ToastAction {
    ToastAction {
        label: L("Copy", "Скопировать").to_owned(),
        run: std::rc::Rc::new(move |_: &mut AppModel, cx: &mut Context<AppModel>| {
            cx.write_to_clipboard(ClipboardItem::new_string(link.clone()));
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_file_of_a_shared_folder_is_temporary() {
        let at = temp_torrent("Лето: 2026?");
        assert!(at.starts_with(std::env::temp_dir()));
        let name = at.file_name().unwrap().to_string_lossy().into_owned();
        assert!(name.starts_with("Лето_ 2026_-") && name.ends_with(".torrent"), "{name}");
    }
}
