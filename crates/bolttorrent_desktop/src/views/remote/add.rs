//! «Add» on the page of a remote server: links and .torrent files of this computer go to the
//! server, which downloads them into a folder of its own. That folder is typed, never picked:
//! this computer's folders mean nothing there.

use std::{path::PathBuf, rc::Rc};

use gpui_kit::component::input::{InputEvent, InputState, Textarea, TextareaState};
use gpui_kit::{
    AnyElement, AppContext as _, AsyncApp, Context, Entity, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, PathPromptOptions, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::{
    api::{RemoteAdd, RemoteAdded, RemoteFault},
    i18n::{L, Lang, lang},
    model::ToastTone,
    theme::{self, Palette},
    views::{
        classic::ui::quoted,
        dialogs::{
            At, Btn, Frame, Size, btn, check, dialog, field, field_err, hint,
            input_frame, links::parse_links, select, svg_btn,
        },
        list::ui::quiet_icon,
    },
};

use super::{RemoteScreen, dialogs::Ask, servers::text_box, torrents, words::said};

const PLACEHOLDER: &str = "magnet:?xt=urn:btih:…\nhttps://example.org/release.torrent";

/// The dialog: its boxes, made anew each time it opens, and what they do not hold.
#[derive(Default)]
pub struct Form {
    boxes: Option<Boxes>,
    pub files: Vec<PathBuf>,
    category: Option<String>,
    stopped: bool,
    sequential: bool,
    busy: bool,
    /// What is wrong with the links, before anything is sent.
    bad: Option<String>,
    fault: Option<RemoteFault>,
}

struct Boxes {
    links: Entity<TextareaState>,
    folder: Entity<InputState>,
    tags: Entity<InputState>,
    _subs: Vec<Subscription>,
}

/// The links in a text, each once, and the words that are none.
pub fn links_in(text: &str) -> (Vec<String>, Vec<String>) {
    let (links, bad) = parse_links(text);
    (links.iter().map(|s| s.key().to_owned()).collect(), bad)
}

/// «iso, keep , » as its tags.
pub fn tags_in(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for t in text.split(',').map(str::trim).filter(|t| !t.is_empty()) {
        if !out.iter().any(|x| x == t) {
            out.push(t.to_owned());
        }
    }
    out
}

impl RemoteScreen {
    /// Opens «Add» with these in it; in an open one they join what is there.
    pub(super) fn open_add(
        &mut self,
        links: Vec<String>,
        files: Vec<PathBuf>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.place != super::Place::Torrents || self.view.is_none() || self.add.busy {
            return;
        }
        if !matches!(self.ask, Some(Ask::Add)) {
            // The category of the list on screen is the likely one.
            let category = self.filter.category.clone().filter(|c| !c.is_empty());
            let links_box = cx.new(|cx| {
                TextareaState::new(window, cx).rows(4).soft_wrap(false).placeholder(PLACEHOLDER)
            });
            let folder = cx.new(|cx| InputState::new(window, cx));
            let tags = cx.new(|cx| {
                InputState::new(window, cx).placeholder(L("e.g. linux, iso", "например, linux, iso"))
            });
            let mut subs = vec![cx.subscribe(&links_box, |this: &mut Self, _, ev: &InputEvent, cx| match ev {
                InputEvent::Change => {
                    this.add.bad = None;
                    this.add.fault = None;
                    cx.notify();
                }
                InputEvent::PressEnter { secondary: true, .. } => this.submit_add(cx),
                _ => {}
            })];
            for b in [&folder, &tags] {
                subs.push(cx.subscribe(b, |this: &mut Self, _, ev: &InputEvent, cx| {
                    if matches!(ev, InputEvent::PressEnter { .. }) {
                        this.submit_add(cx);
                    }
                }));
            }
            let (stopped, sequential) = (self.add.stopped, self.add.sequential);
            let h = links_box.read(cx).focus_handle(cx);
            self.add = Form {
                boxes: Some(Boxes { links: links_box, folder, tags, _subs: subs }),
                category,
                stopped,
                sequential,
                ..Default::default()
            };
            self.ask = Some(Ask::Add);
            self.ask_first = Some(h);
        }
        for f in files {
            if !self.add.files.contains(&f) {
                self.add.files.push(f);
            }
        }
        if let Some(b) = self.add.boxes.as_ref().filter(|_| !links.is_empty()) {
            let text = b.links.read(cx).value().to_string();
            let mut all = links_in(&text).0;
            all.extend(links.into_iter().filter(|l| !text.contains(l.as_str())));
            b.links.clone().update(cx, |s, cx| s.set_value(all.join("\n"), window, cx));
        }
        self.add.bad = None;
        self.add.fault = None;
        cx.notify();
    }

    fn pick_files(&mut self, cx: &mut Context<Self>) {
        let files = PathPromptOptions {
            files: true,
            directories: false,
            multiple: true,
            prompt: None,
        };
        let rx = crate::pick::own_torrents(files, cx);
        let model = self.model.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| match rx.await {
            Ok(Ok(Some(paths))) => {
                let _ = this.update(cx, |this, cx| {
                    for p in paths {
                        if !this.add.files.contains(&p) {
                            this.add.files.push(p);
                        }
                    }
                    this.add.fault = None;
                    this.add.bad = None;
                    cx.notify();
                });
            }
            Ok(Err(e)) => {
                let what = L("Couldn't open the file picker", "Не удалось открыть выбор файла");
                model.update(cx, |m, cx| m.failed(what, &e, cx));
            }
            _ => {}
        })
        .detach();
    }

    pub(super) fn submit_add(&mut self, cx: &mut Context<Self>) {
        let (Some(b), Some(server)) = (&self.add.boxes, self.server().cloned()) else {
            return;
        };
        if self.add.busy || !matches!(self.ask, Some(Ask::Add)) {
            return;
        }
        let (links, bad) = links_in(&b.links.read(cx).value());
        if !bad.is_empty() {
            let few = bad.iter().take(3).cloned().collect::<Vec<_>>().join(", ");
            self.add.bad = Some(match lang() {
                Lang::En => format!("Not a link: {few}. It has to begin with magnet:? or http(s)://."),
                Lang::Ru => format!("Не ссылка: {few}. Она начинается с magnet:? или http(s)://."),
            });
            cx.notify();
            return;
        }
        if links.is_empty() && self.add.files.is_empty() {
            self.add.bad = Some(
                L(
                    "Paste a link or choose a .torrent file.",
                    "Вставьте ссылку или выберите .torrent-файл.",
                )
                .to_owned(),
            );
            cx.notify();
            return;
        }
        let folder = b.folder.read(cx).value().trim().to_owned();
        let req = RemoteAdd {
            links,
            files: self.add.files.clone(),
            stopped: self.add.stopped,
            save_path: (!folder.is_empty()).then_some(folder),
            category: self.add.category.clone(),
            tags: tags_in(&b.tags.read(cx).value()),
            sequential: self.add.sequential,
        };
        self.add.busy = true;
        self.add.fault = None;
        let (run, call) = (self.run, self.api.add(server.id, req));
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let got = call.await;
            let _ = this.update(cx, |this, cx| {
                this.add.busy = false;
                if this.run != run {
                    return;
                }
                match got {
                    Ok(n) => {
                        if matches!(this.ask, Some(Ask::Add)) {
                            this.close_ask(cx);
                        }
                        this.add.files.clear();
                        this.said_added(n, &server.name, cx);
                        this.refresh_now(cx);
                    }
                    Err(f) if f.ends_session() => this.thrown_out(f, cx),
                    // Closed meanwhile: the word goes to a note.
                    Err(f) if !matches!(this.ask, Some(Ask::Add)) => this.failed(f, cx),
                    Err(f) => this.add.fault = Some(f),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    fn said_added(&mut self, n: RemoteAdded, server: &str, cx: &mut Context<Self>) {
        let (some, to) = (torrents(n.added as usize), quoted(server));
        let text = match (lang(), n.failed) {
            (Lang::En, 0) => format!("Sent to {to}: {some}"),
            (Lang::Ru, 0) => format!("Отправлено на {to}: {some}"),
            (Lang::En, f) => format!("Sent to {to}: {some}. Not taken: {f}, maybe they are there already"),
            (Lang::Ru, f) => format!("Отправлено на {to}: {some}. Не принято: {f}, возможно, они там уже есть"),
        };
        let tone = if n.failed == 0 { ToastTone::Ok } else { ToastTone::Info };
        self.toast(text, tone, cx);
    }

    pub(super) fn render_add(&mut self, at: At, p: &Palette, window: &mut Window, cx: &mut Context<Self>) -> AnyElement {
        let Some(b) = &self.add.boxes else {
            return div().into_any_element();
        };
        let (links, folder, tags) = (b.links.clone(), b.folder.clone(), b.tags.clone());
        let Some(v) = self.view.clone() else {
            return div().into_any_element();
        };
        // The folder box says where the torrent goes when it stays empty.
        let own = self
            .add
            .category
            .as_ref()
            .and_then(|c| v.categories.iter().find(|x| x.name == *c))
            .map(|c| c.save_path.clone())
            .filter(|s| !s.is_empty());
        let want: SharedString = own
            .unwrap_or_else(|| L("The server's own folder", "Обычная папка сервера").to_owned())
            .into();
        if *folder.read(cx).presentation().placeholder() != want {
            folder.update(cx, |s, cx| s.set_placeholder(want, window, cx));
        }
        let focused = links.read(cx).focus_handle(cx).is_focused(window);
        let paper = input_frame(focused, self.add.bad.is_some(), p)
            .w_full()
            .pr(px(10.))
            .font_family(theme::font_mono())
            .child(
                Textarea::new(&links)
                    .appearance(false)
                    .bordered(false)
                    .font_family(theme::font_mono())
                    .text_size(theme::fs(12.5))
                    .line_height(theme::fs(19.))
                    .h(px(4. * 19. + 16.)),
            );
        let mut files = div().mt(px(10.)).flex().flex_col().gap(px(4.));
        for (i, f) in self.add.files.iter().enumerate().take(40) {
            let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            files = files.child(
                div()
                    .h(px(30.))
                    .pl(px(10.))
                    .pr(px(2.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .rounded(theme::r(8.))
                    .bg(p.raise_2)
                    .text_size(theme::fs(12.5))
                    .child(theme::svg_icon("file", 16., p.text_3))
                    .child(div().flex_1().min_w_0().truncate().child(name))
                    .child(
                        quiet_icon(SharedString::from(format!("rq-file-out-{i}")), theme::glyph::CLOSE, p)
                            .on_click(cx.listener(move |this, _, _, cx| {
                                if i < this.add.files.len() {
                                    this.add.files.remove(i);
                                }
                                cx.notify();
                            })),
                    ),
            );
        }
        if self.add.files.len() > 40 {
            let n = self.add.files.len() - 40;
            files = files.child(hint(
                match lang() {
                    Lang::En => format!("and {n} more"),
                    Lang::Ru => format!("и ещё {n}"),
                },
                p,
            ));
        }
        let choose = svg_btn(
            "rq-choose-files",
            Btn::Ghost,
            Size::Sm,
            "file-plus",
            L("Choose .torrent files…", "Выбрать .torrent-файлы…"),
            false,
            p,
        )
        .on_click(cx.listener(|this, _, _, cx| this.pick_files(cx)));
        let mut names = vec![L("No category", "Без категории").to_owned()];
        names.extend(v.categories.iter().map(|c| c.name.clone()));
        let chosen = self
            .add
            .category
            .as_ref()
            .and_then(|c| v.categories.iter().position(|x| x.name == *c))
            .map_or(0, |i| i + 1);
        let cats = v.categories.clone();
        let category = select(
            "rq-add-category",
            &names,
            chosen,
            32.,
            p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            Rc::new(move |this: &mut Self, i, _, cx| {
                this.add.category = i.checked_sub(1).and_then(|i| cats.get(i)).map(|c| c.name.clone());
                cx.notify();
            }),
            self.menus.open == Some("rq-add-category"),
        );
        let tick = |id: &'static str, on: bool, label: &'static str, flip: fn(&mut Form)| {
            check(id, on, false, label, p)
                .debug_selector(move || id.into())
                .on_click(cx.listener(move |this, _, _, cx| {
                    flip(&mut this.add);
                    cx.notify();
                }))
        };
        let half = || div().flex_1().min_w(px(200.));
        let body = div()
            .flex()
            .flex_col()
            .pb(px(12.))
            .child(field(L("Links, one per line", "Ссылки, по одной в строке"), paper, p))
            .when_some(self.add.bad.clone(), |d, e| d.child(field_err(e, p)))
            .when(!self.add.files.is_empty(), |d| d.child(files))
            .child(div().mt(px(10.)).flex().child(choose))
            .child(field(
                L("Folder on the server", "Папка на сервере"),
                text_box(&folder, false, false, window, cx, p),
                p,
            ))
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_x(px(12.))
                    .when(!v.categories.is_empty(), |d| {
                        d.child(half().child(field(L("Category", "Категория"), div().flex().child(category), p)))
                    })
                    .when(v.can.tags, |d| {
                        d.child(half().child(field(
                            L("Tags, separated by commas", "Метки через запятую"),
                            text_box(&tags, false, false, window, cx, p),
                            p,
                        )))
                    }),
            )
            .child(
                div()
                    .mt(px(14.))
                    .flex()
                    .flex_col()
                    .items_start()
                    .gap(px(8.))
                    .child(tick(
                        "rq-add-stopped",
                        self.add.stopped,
                        L("Add paused", "Добавить на паузе"),
                        |f| f.stopped = !f.stopped,
                    ))
                    .child(tick(
                        "rq-add-order",
                        self.add.sequential,
                        L("Download in sequential order", "Качать по порядку"),
                        |f| f.sequential = !f.sequential,
                    )),
            )
            .when_some(self.add.fault.clone(), |d, f| {
                d.child(field_err(said(&f, Default::default()).line(), p))
            })
            .when(!self.add.files.is_empty(), |d| {
                d.child(hint(
                    L(
                        "The .torrent files are read here and sent to the server; they stay where they are.",
                        "Файлы .torrent читаются здесь и отправляются на сервер; сами они остаются на месте.",
                    ),
                    p,
                ))
            });
        let busy = self.add.busy;
        let label = if busy { L("Sending…", "Отправляем…") } else { L("Add", "Добавить") };
        let footer = vec![
            btn("rq-add-cancel", Btn::Ghost, Size::Md, None, L("Cancel", "Отмена"), false, p)
                .on_click(cx.listener(|this, _, _, cx| this.close_ask(cx)))
                .into_any_element(),
            btn("rq-add-ok", Btn::Primary, Size::Md, None, label, busy, p)
                .when(!busy, |d| d.on_click(cx.listener(|this, _, _, cx| this.submit_add(cx))))
                .into_any_element(),
        ];
        let sub = match lang() {
            Lang::En => format!("{} downloads them, not this computer", quoted(&v.server.name)),
            Lang::Ru => format!("Качать будет {}, а не этот компьютер", quoted(&v.server.name)),
        };
        dialog(
            Frame {
                id: "rq-add",
                width: 560.,
                title: L("Add to the server", "Добавить на сервер").into(),
                sub: Some(sub.into()),
                body: body.into_any_element(),
                footer: Some(footer),
                at,
                body_scrolls: false,
            },
            &self.ask_focus.handle,
            p,
            window,
            cx,
            Rc::new(|this: &mut Self, _, cx| {
                // Esc and a click outside put an open list away first.
                if !this.menus.close() {
                    this.close_ask(cx);
                }
                cx.notify();
            }),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn remote_add_reads_links_and_tags() {
        let (links, bad) = links_in("magnet:?xt=urn:btih:aa\nhttps://x.example/a.torrent words");
        assert_eq!(links, ["magnet:?xt=urn:btih:aa", "https://x.example/a.torrent"]);
        assert_eq!(bad, ["words"]);
        assert_eq!(tags_in(" iso, keep ,, iso"), ["iso", "keep"]);
        assert!(tags_in(" , ").is_empty());
    }
}
