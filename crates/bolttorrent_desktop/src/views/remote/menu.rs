//! The menus of the page: a torrent's (right click, the menu key, «More»), the servers', the
//! limits', a file's priority, Tablo's filters by category and tag.

use std::sync::Arc;

use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::{App, ClickEvent, Context, WeakEntity, Window, px};

use crate::{
    api::{RemoteAct, RemotePriority, RemoteQueue, RemoteServerAct, RemoteTorrent},
    i18n::L,
    theme,
};

use super::{Hook, RemoteScreen, words};

type Run = std::rc::Rc<dyn Fn(&mut RemoteScreen, &mut Window, &mut Context<RemoteScreen>)>;

fn run(f: impl Fn(&mut RemoteScreen, &mut Window, &mut Context<RemoteScreen>) + 'static) -> Run {
    std::rc::Rc::new(f)
}

/// A line of a menu. It acts once the menu has gone and given the focus back: a dialog it opens
/// then keeps the focus it takes.
fn line(view: &WeakEntity<RemoteScreen>, label: impl Into<gpui_kit::SharedString>, icon: Option<&str>, f: Run) -> PopupMenuItem {
    ticked(view, label, icon, false, f)
}

fn ticked(
    view: &WeakEntity<RemoteScreen>,
    label: impl Into<gpui_kit::SharedString>,
    icon: Option<&str>,
    on: bool,
    f: Run,
) -> PopupMenuItem {
    let view = view.clone();
    PopupMenuItem::new(label)
        .checked(on)
        .icon(theme::menu_icon(icon, on))
        .on_click(move |_: &ClickEvent, window: &mut Window, cx: &mut App| {
            let (view, f) = (view.clone(), f.clone());
            window.defer(cx, move |window, cx| {
                let _ = view.update(cx, |this, cx| f(this, window, cx));
            });
        })
}

impl RemoteScreen {
    pub(super) fn queue(&mut self, to: RemoteQueue, cx: &mut Context<Self>) {
        if self.view.as_ref().is_some_and(|v| v.transfer.queueing) {
            self.act_on(RemoteAct::Queue(to), |t| t.queue > 0, cx);
        }
    }

    /// What can be done with the picked torrents.
    pub(super) fn row_menu(&mut self, at: impl Into<Hook>, window: &mut Window, cx: &mut Context<Self>) {
        let list = self.targets();
        let Some(v) = self.view.clone().filter(|_| !list.is_empty()) else {
            return;
        };
        let (can_start, can_stop) = self.can();
        let view = cx.entity().downgrade();
        let one = <[Arc<RemoteTorrent>; 1]>::try_from(list.clone()).ok().map(|[t]| t);
        let forced = list.iter().all(|t| t.forced && !t.status.stopped());
        let queued = v.transfer.queueing && list.iter().any(|t| t.queue > 0);
        let every = |f: &dyn Fn(&RemoteTorrent) -> bool| list.iter().all(|t| f(t));
        let categories: Vec<(String, bool)> =
            v.categories.iter().map(|c| (c.name.clone(), every(&|t| t.category == c.name))).collect();
        let bare = every(&|t| t.category.is_empty());
        let tags: Vec<(String, bool)> =
            v.tags.iter().map(|x| (x.clone(), every(&|t| t.tags.contains(x)))).collect();
        let can_tag = v.can.tags;
        let details = self.details.open;
        let menu = PopupMenu::build(window, cx, move |mut menu, window, cx| {
            if can_start {
                menu = menu.item(line(&view, L("Resume", "Продолжить"), Some("play"), run(|this, _, cx| this.start(cx))));
            }
            if can_stop {
                menu = menu.item(line(&view, L("Pause", "Пауза"), Some("pause"), run(|this, _, cx| this.stop(cx))));
            }
            menu = menu.item(line(
                &view,
                if forced { L("Back to the queue", "Вернуть в очередь") } else { L("Force start", "Запустить вне очереди") },
                Some("fast-forward"),
                run(move |this, _, cx| this.act_on(RemoteAct::Force(!forced), |_| true, cx)),
            ));
            menu = menu.separator();
            if !details {
                menu = menu.item(line(&view, L("Details", "Подробнее"), Some("info"), run(|this, _, cx| {
                    if !this.details.open {
                        this.toggle_details(cx);
                    }
                })));
            }
            let (v1, cats) = (view.clone(), categories.clone());
            menu = menu.submenu_with_icon(
                Some(theme::menu_icon(Some("folder"), false)),
                L("Category", "Категория"),
                window,
                cx,
                move |mut m, _, _| {
                    m = m.item(ticked(&v1, L("No category", "Без категории"), None, bare, run(|this, _, cx| {
                        this.act_on(RemoteAct::Category(String::new()), |t| !t.category.is_empty(), cx)
                    })));
                    for (name, on) in cats.clone() {
                        let to = name.clone();
                        m = m.item(ticked(&v1, name, None, on, run(move |this, _, cx| {
                            let to = to.clone();
                            this.act_on(RemoteAct::Category(to.clone()), move |t| t.category != to, cx)
                        })));
                    }
                    m.separator()
                        .item(line(&v1, L("New category…", "Новая категория…"), Some("folder-plus"), run(|this, window, cx| {
                            let list = this.targets();
                            this.ask_category(list, window, cx)
                        })))
                        .min_w(px(200.))
                        .scrollable(true)
                },
            );
            if can_tag {
                let (v2, tags) = (view.clone(), tags.clone());
                menu = menu.submenu_with_icon(
                    Some(theme::menu_icon(Some("tag"), false)),
                    L("Tags", "Метки"),
                    window,
                    cx,
                    move |mut m, _, _| {
                        for (name, on) in tags.clone() {
                            let tag = name.clone();
                            m = m.item(ticked(&v2, name, None, on, run(move |this, _, cx| {
                                let one = vec![tag.clone()];
                                let act = if on {
                                    RemoteAct::Tags { add: Vec::new(), remove: one }
                                } else {
                                    RemoteAct::Tags { add: one, remove: Vec::new() }
                                };
                                this.act_on(act, |_| true, cx)
                            })));
                        }
                        if !tags.is_empty() {
                            m = m.separator();
                        }
                        m.item(line(&v2, L("New tag…", "Новая метка…"), Some("plus"), run(|this, window, cx| {
                            let list = this.targets();
                            this.ask_tags(list, window, cx)
                        })))
                        .min_w(px(200.))
                        .scrollable(true)
                    },
                );
            }
            menu = menu.item(line(&view, L("Speed limits…", "Пределы скорости…"), Some("gauge"), run(|this, window, cx| {
                let list = this.targets();
                this.ask_limits(Some(list), window, cx)
            })));
            if queued {
                let v3 = view.clone();
                menu = menu.submenu_with_icon(
                    Some(theme::menu_icon(Some("list-ordered"), false)),
                    L("Queue", "Очередь"),
                    window,
                    cx,
                    move |m, _, _| {
                        let to = |label, icon, q| line(&v3, label, Some(icon), run(move |this, _, cx| this.queue(q, cx)));
                        m.item(to(L("Move to top of queue", "Первым в очереди"), "arrow-up-to-line", RemoteQueue::Top))
                            .item(to(L("Move up in queue", "Выше в очереди"), "arrow-up", RemoteQueue::Up))
                            .item(to(L("Move down in queue", "Ниже в очереди"), "arrow-down", RemoteQueue::Down))
                            .item(to(L("Move to bottom of queue", "Последним в очереди"), "arrow-down-to-line", RemoteQueue::Bottom))
                    },
                );
            }
            menu = menu
                .separator()
                .item(line(&view, L("Announce now", "Обновить трекеры"), Some("megaphone"), run(|this, _, cx| {
                    this.act_said(RemoteAct::Reannounce, L("The server asks its trackers now", "Сервер опрашивает трекеры"), cx)
                })))
                .item(line(&view, L("Check files", "Проверить файлы"), Some("scan-search"), run(|this, _, cx| {
                    this.act_said(RemoteAct::Recheck, L("The server checks the files", "Сервер проверяет файлы"), cx)
                })));
            if let Some(t) = &one {
                let (v4, t) = (view.clone(), t.clone());
                menu = menu.submenu_with_icon(
                    Some(theme::menu_icon(Some("copy"), false)),
                    L("Copy", "Скопировать"),
                    window,
                    cx,
                    move |m, _, _| {
                        let copy = |label: &'static str, text: String, done: &'static str| {
                            line(&v4, label, None, run(move |this, _, cx| this.copy(text.clone(), done, cx))).disabled(false)
                        };
                        let mut m = m
                            .item(copy(L("Name", "Название"), t.name.clone(), L("Name copied", "Название скопировано")))
                            .item(copy(L("Info hash", "Инфо-хеш"), t.hash.clone(), L("Info hash copied", "Инфо-хеш скопирован")));
                        if !t.magnet.is_empty() {
                            m = m.item(copy(L("Magnet link", "Magnet-ссылка"), t.magnet.clone(), L("Magnet link copied", "Magnet-ссылка скопирована")));
                        }
                        m.item(copy(L("Folder on the server", "Папка на сервере"), t.save_path.clone(), L("Folder copied", "Папка скопирована")))
                    },
                );
            }
            menu.separator()
                .item(line(&view, L("Remove…", "Убрать…"), Some("trash"), run(|this, _, cx| this.ask_remove(cx))))
                .min_w(px(220.))
        });
        self.hang(menu, at, window, cx);
    }

    /// An action that shows nothing by itself at once: a note says it was asked for.
    fn act_said(&mut self, act: RemoteAct, done: &'static str, cx: &mut Context<Self>) {
        let hashes = self.targets().iter().map(|t| t.hash.clone()).collect();
        self.act(hashes, act, Some(done.to_owned()), cx);
    }

    /// The other servers, this one's settings, and the way out of it.
    pub(super) fn server_menu(&mut self, at: impl Into<Hook>, window: &mut Window, cx: &mut Context<Self>) {
        let view = cx.entity().downgrade();
        let now = self.api.connected().map(|s| s.id);
        let servers = self.servers.clone();
        let menu = PopupMenu::build(window, cx, move |mut menu, _, _| {
            for s in &servers {
                let on = Some(&s.id) == now.as_ref();
                let to = s.clone();
                menu = menu.item(ticked(&view, s.name.clone(), None, on, run(move |this, window, cx| {
                    this.go_to(to.clone(), window, cx)
                })));
            }
            let of = servers.iter().find(|s| Some(&s.id) == now.as_ref()).cloned();
            menu = menu.separator().item(line(&view, L("Servers and sign-in…", "Серверы и вход…"), Some("settings-2"), run(move |this, window, cx| {
                this.show_servers(of.clone(), window, cx)
            })));
            menu.item(line(&view, L("Disconnect", "Отключиться"), Some("log-out"), run(|this, window, cx| this.disconnect(window, cx))))
                .min_w(px(240.))
                .scrollable(true)
        });
        self.hang(menu, at, window, cx);
    }

    /// The whole server's limits, from the foot of the page.
    pub(super) fn limits_menu(&mut self, at: impl Into<Hook>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(alt) = self.view.as_ref().map(|v| v.transfer.alt_limits) else { return };
        let view = cx.entity().downgrade();
        let menu = PopupMenu::build(window, cx, move |menu, _, _| {
            menu.item(line(&view, L("Speed limits…", "Пределы скорости…"), Some("gauge"), run(|this, window, cx| {
                this.ask_limits(None, window, cx)
            })))
            .item(ticked(&view, L("Alternative limits", "Альтернативные пределы"), None, alt, run(move |this, _, cx| {
                this.server_act(RemoteServerAct::AltLimits(!alt), |_, _| {}, cx)
            })))
            .min_w(px(220.))
        });
        self.hang(menu, at, window, cx);
    }

    pub(super) fn priority_menu(&mut self, index: u32, now: RemotePriority, at: impl Into<Hook>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(hash) = self.cursor.clone() else { return };
        let view = cx.entity().downgrade();
        let menu = PopupMenu::build(window, cx, move |mut menu, _, _| {
            for to in [RemotePriority::Max, RemotePriority::High, RemotePriority::Normal, RemotePriority::Skip] {
                let hash = hash.clone();
                menu = menu.item(ticked(&view, words::priority(to), None, to == now, run(move |this, _, cx| {
                    let act = RemoteAct::Files { files: vec![index], priority: to };
                    this.act(vec![hash.clone()], act, None, cx)
                })));
            }
            menu.min_w(px(170.))
        });
        self.hang(menu, at, window, cx);
    }

    /// Tablo's filter by category (else by tag).
    pub(super) fn filter_menu(&mut self, categories: bool, at: impl Into<Hook>, window: &mut Window, cx: &mut Context<Self>) {
        let Some(v) = self.view.clone() else { return };
        let view = cx.entity().downgrade();
        let now = if categories { self.filter.category.clone() } else { self.filter.tag.clone() };
        let counts = if categories { self.derived.counts.categories.clone() } else { self.derived.counts.tags.clone() };
        let names: Vec<String> = if categories {
            v.categories.iter().map(|c| c.name.clone()).collect()
        } else {
            v.tags.clone()
        };
        let menu = PopupMenu::build(window, cx, move |mut menu, _, _| {
            let (all, none) = if categories {
                (L("All categories", "Все категории"), L("No category", "Без категории"))
            } else {
                (L("All tags", "Все метки"), L("No tags", "Без меток"))
            };
            let one = |menu: PopupMenu, label: String, to: Option<String>| {
                let on = now == to;
                menu.item(ticked(&view, label, None, on, run(move |this, _, cx| {
                    let to = to.clone();
                    this.set_filter(
                        |f| if categories { f.category = to } else { f.tag = to },
                        cx,
                    )
                })))
            };
            let with = |name: &str, label: &str| format!("{label} · {}", counts.get(name).copied().unwrap_or(0));
            menu = one(menu, all.to_owned(), None);
            for n in &names {
                menu = one(menu, with(n, n), Some(n.clone()));
            }
            one(menu, with("", none), Some(String::new())).min_w(px(200.)).scrollable(true)
        });
        self.hang(menu, at, window, cx);
    }
}
