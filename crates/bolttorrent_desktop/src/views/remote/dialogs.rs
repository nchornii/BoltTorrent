//! The questions of the page: removing with or without the files, speed limits of torrents or
//! of the whole server, a new category, new tags.

use std::{rc::Rc, sync::Arc};

use gpui_kit::component::input::InputState;
use gpui_kit::{
    AnyElement, Context, Entity, Focusable as _, InteractiveElement as _, IntoElement,
    ParentElement as _, StatefulInteractiveElement as _, Styled as _, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::theme::Words as _;
use crate::{
    api::{RemoteAct, RemoteCategory, RemoteServerAct, RemoteTorrent},
    i18n::{L, Lf},
    theme::{self, Palette},
    views::{
        classic::ui::quoted,
        dialogs::{
            At, Btn, Frame, OnClose, Size, btn, check, dialog, field, field_err, focus_later, hint, question,
        },
    },
};

use super::{RemoteScreen, add::tags_in, named, servers::text_box, torrents};

/// The torrents a question is about, as they were when it was asked.
pub type List = Rc<Vec<Arc<RemoteTorrent>>>;

#[derive(Clone)]
pub enum Ask {
    Add,
    /// `files`: what they downloaded goes from the server's disk too.
    Remove { list: List, files: bool },
    /// None: the whole server.
    Limits(Option<List>),
    /// A new category, for these torrents if there are any.
    Category(List),
    Tags(List),
}

/// A box of limits: KB/s; empty or 0 lifts it. None: not a number.
pub fn limit_in(text: &str) -> Option<u64> {
    let t = text.trim();
    if t.is_empty() {
        return Some(0);
    }
    // The server keeps it in 32 bits of bytes a second.
    t.parse::<u64>().ok()?.checked_mul(1024).filter(|b| *b <= i32::MAX as u64)
}

/// A category's name as the server takes it: no backslash, no empty part between slashes.
pub fn category_ok(name: &str) -> bool {
    !name.contains('\\') && !name.split('/').any(|p| p.trim().is_empty())
}

fn hashes(l: &List) -> Vec<String> {
    l.iter().map(|t| t.hash.clone()).collect()
}

impl RemoteScreen {
    pub(super) fn close_ask(&mut self, cx: &mut Context<Self>) {
        self.menus.close();
        (self.ask, self.ask_first) = (None, None);
        cx.notify();
    }

    fn set_box(&self, which: impl Fn(&super::Boxes) -> &Entity<InputState>, text: String, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(b) = &self.boxes {
            which(b).clone().update(cx, |s, cx| s.set_value(text, window, cx));
        }
    }

    fn start_in(&mut self, which: impl Fn(&super::Boxes) -> &Entity<InputState>, cx: &gpui_kit::App) {
        self.ask_first = self.boxes.as_ref().map(|b| which(b).read(cx).focus_handle(cx));
    }

    pub(super) fn ask_remove(&mut self, cx: &mut Context<Self>) {
        let list = self.targets();
        if list.is_empty() || self.ask.is_some() {
            return;
        }
        self.ask = Some(Ask::Remove { list: Rc::new(list), files: false });
        cx.notify();
    }

    /// The limits of the picked torrents, or of the server (`None`).
    pub(super) fn ask_limits(&mut self, of: Option<Vec<Arc<RemoteTorrent>>>, window: &mut Window, cx: &mut Context<Self>) {
        let one = |f: fn(&RemoteTorrent) -> u64, l: &[Arc<RemoteTorrent>]| {
            let first = l.first().map(|t| f(t)).unwrap_or_default();
            if l.iter().all(|t| f(t) == first) { first } else { 0 }
        };
        let (down, up) = match (&of, &self.view) {
            (Some(l), _) if l.is_empty() => return,
            (Some(l), _) => (one(|t| t.down_limit, l), one(|t| t.up_limit, l)),
            (None, Some(v)) => (v.transfer.down_limit, v.transfer.up_limit),
            _ => return,
        };
        let text = |b: u64| if b == 0 { String::new() } else { (b / 1024).max(1).to_string() };
        self.set_box(|b| &b.down, text(down), window, cx);
        self.set_box(|b| &b.up, text(up), window, cx);
        self.ask = Some(Ask::Limits(of.map(Rc::new)));
        self.start_in(|b| &b.down, cx);
        cx.notify();
    }

    pub(super) fn ask_category(&mut self, list: Vec<Arc<RemoteTorrent>>, window: &mut Window, cx: &mut Context<Self>) {
        self.set_box(|b| &b.fresh, String::new(), window, cx);
        self.set_box(|b| &b.folder, String::new(), window, cx);
        self.ask = Some(Ask::Category(Rc::new(list)));
        self.start_in(|b| &b.fresh, cx);
        cx.notify();
    }

    pub(super) fn ask_tags(&mut self, list: Vec<Arc<RemoteTorrent>>, window: &mut Window, cx: &mut Context<Self>) {
        self.set_box(|b| &b.fresh, String::new(), window, cx);
        self.ask = Some(Ask::Tags(Rc::new(list)));
        self.start_in(|b| &b.fresh, cx);
        cx.notify();
    }

    fn typed_in(&self, which: impl Fn(&super::Boxes) -> &Entity<InputState>, cx: &gpui_kit::App) -> String {
        self.boxes.as_ref().map(|b| which(b).read(cx).value().trim().to_owned()).unwrap_or_default()
    }

    /// Whether what is typed can be sent.
    fn fits(&self, ask: &Ask, cx: &gpui_kit::App) -> bool {
        match ask {
            Ask::Limits(_) => {
                limit_in(&self.typed_in(|b| &b.down, cx)).is_some() && limit_in(&self.typed_in(|b| &b.up, cx)).is_some()
            }
            Ask::Category(_) => {
                let name = self.typed_in(|b| &b.fresh, cx);
                !name.is_empty() && category_ok(&name)
            }
            Ask::Tags(_) => !tags_in(&self.typed_in(|b| &b.fresh, cx)).is_empty(),
            _ => true,
        }
    }

    /// The main button of the open question, or Enter in one of its boxes.
    pub(super) fn answer(&mut self, cx: &mut Context<Self>) {
        let Some(ask) = self.ask.clone() else { return };
        if !self.fits(&ask, cx) {
            return;
        }
        match ask {
            Ask::Add => return self.submit_add(cx),
            Ask::Remove { list, files } => {
                let some = named(&list);
                let done = match files {
                    false => Lf!(
                        "Removed from the server: {some}. The files are still there",
                        "Убрано с сервера: {some}. Файлы остались там",
                    ),
                    true => Lf!(
                        "Deleted from the server with the files: {some}",
                        "Удалено с сервера вместе с файлами: {some}",
                    ),
                };
                self.act(hashes(&list), RemoteAct::Remove { files }, Some(done), cx);
            }
            Ask::Limits(of) => {
                let down = limit_in(&self.typed_in(|b| &b.down, cx)).unwrap_or_default();
                let up = limit_in(&self.typed_in(|b| &b.up, cx)).unwrap_or_default();
                match of {
                    Some(l) => self.act(hashes(&l), RemoteAct::Limits { down, up }, None, cx),
                    None => self.server_act(RemoteServerAct::Limits { down, up }, |_, _| {}, cx),
                }
            }
            Ask::Category(list) => {
                let name = self.typed_in(|b| &b.fresh, cx);
                let save_path = self.typed_in(|b| &b.folder, cx);
                let known = self.view.as_ref().is_some_and(|v| v.categories.iter().any(|c| c.name == name));
                let of = hashes(&list);
                if known {
                    self.act(of, RemoteAct::Category(name), None, cx);
                } else {
                    let act = RemoteServerAct::NewCategory(RemoteCategory { name: name.clone(), save_path });
                    self.server_act(act, move |this, cx| this.act(of, RemoteAct::Category(name), None, cx), cx);
                }
            }
            Ask::Tags(list) => {
                let add = tags_in(&self.typed_in(|b| &b.fresh, cx));
                self.act(hashes(&list), RemoteAct::Tags { add, remove: Vec::new() }, None, cx);
            }
        }
        self.close_ask(cx);
    }

    /// The open question, or the one on its way out.
    pub(super) fn render_ask(&mut self, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> Option<AnyElement> {
        self.ask_focus.sync(self.ask.is_some(), window, cx);
        // After the card took the focus, so that the box wins.
        if let Some(h) = self.ask_first.take() {
            focus_later(h, window, cx);
        }
        let (ask, at) = self.shown.tick(self.ask.clone(), window, cx)?;
        Some(match &ask {
            Ask::Add => self.render_add(at, p, window, cx),
            Ask::Remove { list, files } => self.render_remove(list, *files, at, p, window, cx),
            Ask::Limits(of) => self.render_limits(&ask, of.as_ref(), at, p, window, cx),
            Ask::Category(list) => self.render_category(&ask, list, at, p, window, cx),
            Ask::Tags(list) => self.render_tags(&ask, list, at, p, window, cx),
        })
    }

    fn render_remove(&self, list: &List, files: bool, at: At, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let server = self.server().map(|s| quoted(&s.name)).unwrap_or_default();
        let mut names = div().col().gap(px(2.));
        for t in list.iter().take(5) {
            names = names.child(div().truncate().text_color(p.text).child(t.name.clone()));
        }
        if list.len() > 5 {
            let more = list.len() - 5;
            names = names.child(div().text_color(p.text_3).child(Lf!("and {more} more", "и ещё {more}")));
        }
        let body = div()
            .col()
            .gap(px(14.))
            .pb(px(12.))
            .text_size(theme::fs(13.))
            .child(names)
            .child(
                div().flex().child(
                    check(
                        "rq-remove-files",
                        files,
                        false,
                        L("Delete the downloaded files on the server too", "Удалить и скачанные файлы на сервере"),
                        p,
                    )
                    .debug_selector(|| "rq-remove-files".into())
                    .on_click(cx.listener(|this, _, _, cx| {
                        if let Some(Ask::Remove { files, .. }) = &mut this.ask {
                            *files = !*files;
                        }
                        cx.notify();
                    })),
                ),
            )
            .child(div().text_color(if files { p.red } else { p.text_3 }).child(if files {
                L(
                    "The files go from the server's disk. You can't get them back from here.",
                    "Файлы исчезнут с диска сервера. Вернуть их отсюда нельзя.",
                )
            } else {
                L("The files stay on the server.", "Файлы останутся на сервере.")
            }));
        let (kind, label) = if files {
            (Btn::Danger, L("Delete with files", "Удалить с файлами"))
        } else {
            (Btn::Caution, L("Remove", "Убрать"))
        };
        let title = match list.len() {
            1 => Lf!("Remove this torrent from {server}?", "Убрать этот торрент с {server}?"),
            n => Lf!("Remove {torrents} from {server}?", "Убрать {torrents} с {server}?", torrents = torrents(n)),
        };
        let footer = self.footer("rq-remove-ok", kind, label, true, p, cx);
        let frame = frame("rq-remove-ask", title, None, body.into_any_element(), footer, at);
        let close: OnClose<Self> = Rc::new(|this, _, cx| this.close_ask(cx));
        if files {
            // The server deletes them for good: Enter does not press that button.
            return dialog(frame, &self.ask_focus.handle, p, window, cx, close);
        }
        let ok: OnClose<Self> = Rc::new(|this, _, cx| this.answer(cx));
        question(frame, &self.ask_focus.handle, p, window, cx, close, ok)
    }

    fn render_limits(&self, ask: &Ask, of: Option<&List>, at: At, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(b) = &self.boxes else { return div().into_any_element() };
        let ok = self.fits(ask, cx);
        let alt = self.view.as_ref().is_some_and(|v| v.transfer.alt_limits);
        let (title, sub) = match of {
            Some(l) => (L("Speed limits", "Пределы скорости").to_owned(), named(l)),
            None => (
                if alt {
                    L("Alternative speed limits", "Альтернативные пределы скорости").to_owned()
                } else {
                    L("The server's speed limits", "Пределы скорости сервера").to_owned()
                },
                self.server().map(|s| s.name.clone()).unwrap_or_default(),
            ),
        };
        let mixed = of.is_some_and(|l| {
            l.iter().any(|t| (t.down_limit, t.up_limit) != (l[0].down_limit, l[0].up_limit))
        });
        let bad = |s: &Entity<InputState>| limit_in(&s.read(cx).value()).is_none();
        let half = || div().flex_1().min_w(px(150.));
        let (bad_down, bad_up) = (bad(&b.down), bad(&b.up));
        let body = div()
            .col()
            .pb(px(12.))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_x(px(12.))
                    .child(half().child(field(
                        L("Download, KB/s", "Приём, КБ/с"),
                        text_box(&b.down, bad_down, false, window, cx, p),
                        p,
                    )))
                    .child(half().child(field(
                        L("Upload, KB/s", "Отдача, КБ/с"),
                        text_box(&b.up, bad_up, false, window, cx, p),
                        p,
                    ))),
            )
            .child(if ok {
                hint(
                    if mixed {
                        L(
                            "These torrents have different limits now; the ones here replace them all. Leave empty for no limit.",
                            "Сейчас пределы у них разные; эти заменят их у всех. Пустое поле: без предела.",
                        )
                    } else {
                        L("Leave empty for no limit.", "Пустое поле: без предела.")
                    },
                    p,
                )
            } else {
                field_err(L("Enter a whole number or leave the box empty.", "Введите целое число или оставьте поле пустым."), p)
            });
        self.small("rq-limits-ask", title, Some(sub), body.into_any_element(), L("Set", "Задать"), ok, at, p, window, cx)
    }

    fn render_category(&self, ask: &Ask, list: &List, at: At, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(b) = &self.boxes else { return div().into_any_element() };
        let name = b.fresh.read(cx).value().trim().to_owned();
        let bad = !name.is_empty() && !category_ok(&name);
        let body = div()
            .col()
            .pb(px(12.))
            .child(field(L("Name", "Название"), text_box(&b.fresh, bad, false, window, cx, p), p))
            .when(bad, |d| {
                d.child(field_err(
                    L(
                        "A name can't contain \\ or //, or begin or end with a slash.",
                        "В названии не может быть \\ и //, а косая черта не может стоять в начале или в конце.",
                    ),
                    p,
                ))
            })
            .child(field(
                L("Its folder on the server", "Её папка на сервере"),
                text_box(&b.folder, false, false, window, cx, p),
                p,
            ));
        let sub = (!list.is_empty()).then(|| named(list));
        self.small(
            "rq-category-ask",
            L("New category", "Новая категория").to_owned(),
            sub,
            body.into_any_element(),
            L("Create", "Создать"),
            self.fits(ask, cx),
            at,
            p,
            window,
            cx,
        )
    }

    fn render_tags(&self, ask: &Ask, list: &List, at: At, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(b) = &self.boxes else { return div().into_any_element() };
        let body = div().col().pb(px(12.)).child(field(
            L("Tags, separated by commas", "Метки через запятую"),
            text_box(&b.fresh, false, false, window, cx, p),
            p,
        ));
        self.small(
            "rq-tags-ask",
            L("Add tags", "Добавить метки").to_owned(),
            Some(named(list)),
            body.into_any_element(),
            L("Add", "Добавить"),
            self.fits(ask, cx),
            at,
            p,
            window,
            cx,
        )
    }

    #[allow(clippy::too_many_arguments)]
    fn small(
        &self,
        id: &'static str,
        title: String,
        sub: Option<String>,
        body: AnyElement,
        ok: &'static str,
        fits: bool,
        at: At,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let footer = self.footer("rq-ask-ok", Btn::Primary, ok, fits, p, cx);
        dialog(
            frame(id, title, sub, body, footer, at),
            &self.ask_focus.handle,
            p,
            window,
            cx,
            Rc::new(|this: &mut Self, _, cx| this.close_ask(cx)),
        )
    }

    fn footer(&self, id: &'static str, kind: Btn, label: &'static str, on: bool, p: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        vec![
            btn("rq-ask-cancel", Btn::Ghost, Size::Md, None, L("Cancel", "Отмена"), false, p)
                .on_click(cx.listener(|this, _, _, cx| this.close_ask(cx)))
                .into_any_element(),
            btn(id, kind, Size::Md, None, label, !on, p)
                .when(on, |d| d.on_click(cx.listener(|this, _, _, cx| this.answer(cx))))
                .into_any_element(),
        ]
    }
}

fn frame(id: &'static str, title: String, sub: Option<String>, body: AnyElement, footer: Vec<AnyElement>, at: At) -> Frame {
    Frame {
        id,
        width: crate::views::dialogs::QUESTION_W,
        title: title.into(),
        sub: sub.map(Into::into),
        body,
        footer: Some(footer),
        at,
        body_scrolls: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_limits_and_names_are_checked_before_they_go() {
        assert_eq!(limit_in(""), Some(0));
        assert_eq!(limit_in(" 0 "), Some(0));
        assert_eq!(limit_in("512"), Some(512 * 1024));
        assert_eq!(limit_in("1.5"), None);
        assert_eq!(limit_in("-3"), None);
        assert_eq!(limit_in("99999999999"), None);
        assert!(category_ok("films") && category_ok("films/new"));
        assert!(!category_ok("/films") && !category_ok("films/") && !category_ok("a//b") && !category_ok("a\\b"));
    }
}
