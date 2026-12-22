//! Privacy (the IP blocklist, banned peers and bans by range, the SOCKS5 proxy, the system proxy
//! and anonymous mode), and the watched folders and categories of Downloads (in the «Группы» rows).

use gpui_kit::{
    Context, Div, Focusable as _, InteractiveElement as _, ParentElement as _, SharedString,
    StatefulInteractiveElement as _, Styled as _, Window, div, px,
};

use super::{Key, SettingsView, category_rules::rules_line, defaults, fmt_num, help::Term, same_path, tr, ui};
use crate::{
    api::{AppSettings, Category, EngineSettings, Filed},
    i18n::{L, plural},
    model::Lane,
    theme::Palette,
    views::dialogs::leaf,
};

impl SettingsView {
    pub(super) fn privacy(
        &mut self,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let d = defaults::engine();

        // ---- IP blocklist ---------------------------------------------------------------------
        let n = s.blocklist_count;
        let mut list_warn = None;
        let list_hint = if s.blocklist.is_none() {
            L(
                "A link or a file of IP ranges (.p2p, .dat, .txt). BoltTorrent doesn't connect to addresses in it. Empty: off.",
                "Ссылка или файл с\u{a0}диапазонами IP (.p2p, .dat, .txt). С\u{a0}адресами из него BoltTorrent не соединяется. Пусто\u{a0}— выключено.",
            )
            .to_owned()
        } else if n > 0 {
            let word = plural(
                n,
                ["range", "ranges"],
                ["диапазон", "диапазона", "диапазонов"],
            );
            tr(
                format!(
                    "{} {word} loaded. BoltTorrent doesn't connect to peers in them.",
                    fmt_num(n)
                ),
                format!(
                    "Загружено: {} {word}. BoltTorrent не соединяется с\u{a0}пирами из них",
                    fmt_num(n)
                ),
            )
        } else {
            list_warn = Some(L(
                "No ranges loaded from it yet. BoltTorrent keeps trying. If this stays, check that the address opens or the file exists.",
                "Из него пока ничего не загружено. BoltTorrent пробует снова. Если так и останется, проверьте, что адрес открывается или файл на месте",
            ));
            L(
                "An address or a file of IP ranges.",
                "Адрес или файл с\u{a0}диапазонами IP",
            )
            .to_owned()
        };
        let list_title = L("Blocked address list", "Список заблокированных адресов");
        let list_state = self.field(
            Key::Blocklist,
            Some(s.blocklist.clone().unwrap_or_default()),
            L(
                "https://… or C:\\Lists\\blocklist.p2p",
                "https://… или C:\\Lists\\blocklist.p2p",
            ),
            window,
            cx,
        );
        self.titles.insert(Key::Blocklist, list_title.into());
        let list_focus = list_state.read(cx).focus_handle(cx);
        let list_error = self.fields.get(&Key::Blocklist).and_then(|f| f.error.clone());
        let file_btn = ui::button("set-list-file", Some("file"), L("File…", "Файл…"), p)
            .on_click(cx.listener(|this, _, _, cx| {
                this.pick_path(false, cx, |this, f, cx| {
                    this.save_engine(
                        L(
                            "Couldn't change the blocklist",
                            "Не удалось сменить чёрный список",
                        ),
                        cx,
                        |o| o.blocklist = Some(f),
                    )
                });
            }));
        let blocklist = ui::Row::new("set-blocklist", list_title)
            .hint(list_hint)
            .warn(list_warn)
            .error(list_error.clone())
            .keywords("blocklist ip filter p2p dat чёрный список фильтр")
            .help(Term::Blocklist)
            .focus_on_label(list_focus.clone())
            .wide()
            .control(
                div()
                    .w_full()
                    .flex()
                    .items_center()
                    .gap(px(6.))
                    .child(ui::text_box(
                        &list_state,
                        list_focus.clone(),
                        list_focus.is_focused(window),
                        list_error.is_some(),
                        None,
                        p,
                    ))
                    .child(file_btn),
            )
            .changed(
                s.blocklist != d.blocklist,
                cx.listener(|this, _, _, cx| {
                    this.save_engine(
                        L(
                            "Couldn't change the blocklist",
                            "Не удалось сменить чёрный список",
                        ),
                        cx,
                        |o| o.blocklist = None,
                    )
                }),
            );
        let lists = ui::Group::new(L("IP blocklist", "Чёрный список IP"))
            .icon("shield-x")
            .about(L(
                "BoltTorrent never connects to the addresses on this list",
                "BoltTorrent не соединяется с адресами из этого списка",
            ))
            .row(blocklist);

        // ---- banned peers ---------------------------------------------------------------------
        let words = "ban banned unban блокировка заблокированные разблокировать";
        let mut banned = ui::Group::new(L("Banned peers", "Заблокированные пиры"))
            .icon("ban")
            .about(L(
                "Addresses you banned yourself: here, or on the Peers tab of a torrent's details",
                "Адреса, которые вы заблокировали сами: здесь или в подробностях раздачи, на вкладке «Пиры»",
            ));
        for (i, ip) in s.banned.iter().enumerate() {
            let ip_c = ip.clone();
            banned = banned.row(
                ui::Row::new(SharedString::from(format!("set-banned-{i}")), ip.clone())
                    .mono()
                    .keywords(words)
                    .control(
                        ui::acts().child(
                            ui::x_btn(
                                SharedString::from(format!("set-unban-{i}")),
                                "x",
                                tr(format!("Unban {ip}"), format!("Разблокировать {ip}")),
                                p,
                            )
                            .on_click(
                                cx.listener(move |this, _, _, cx| this.unban(ip_c.clone(), cx)),
                            ),
                        ),
                    ),
            );
        }
        let banned = banned.row(self.ban_row(p, window, cx));

        // ---- proxy and anonymous mode ---------------------------------------------------------
        let air = self.air_on(cx);
        let proxy_title = L("SOCKS5 proxy", "Прокси SOCKS5");
        let proxy_state = self.field(
            Key::Proxy,
            Some(s.intake_proxy.clone().unwrap_or_default()),
            "socks5h://127.0.0.1:1080",
            window,
            cx,
        );
        self.titles.insert(Key::Proxy, proxy_title.into());
        let proxy_focus = proxy_state.read(cx).focus_handle(cx);
        let proxy_error = self.fields.get(&Key::Proxy).and_then(|f| f.error.clone());
        let proxy = ui::Row::new("set-proxy", proxy_title)
            .hint(ui::and_air(
                air,
                L(
                    "Peers and HTTP trackers go through it; with socks5h:// name lookups do too. While it is set, DHT, LSD, UPnP, uTP and UDP trackers are off. Empty: off.",
                    "Пиры и HTTP-трекеры идут через прокси; с\u{a0}socks5h:// через него идут и запросы имён. Пока прокси задан, выключены DHT, LSD, UPnP, uTP и UDP-трекеры. Пусто\u{a0}— выключено.",
                ),
                L(
                    "Seeding through the VPN never uses it.",
                    "Раздача через VPN прокси не использует.",
                ),
            ))
            .error(proxy_error.clone())
            .keywords("proxy socks socks5 socks5h прокси")
            .help(Term::Proxy)
            .focus_on_label(proxy_focus.clone())
            .wide()
            .control(div().w_full().flex().child(ui::text_box(
                &proxy_state,
                proxy_focus.clone(),
                proxy_focus.is_focused(window),
                proxy_error.is_some(),
                None,
                p,
            )))
            .changed(
                s.intake_proxy != d.intake_proxy,
                cx.listener(|this, _, _, cx| {
                    this.save_engine(
                        L("Couldn't change the proxy", "Не удалось сменить прокси"),
                        cx,
                        |o| o.intake_proxy = None,
                    )
                }),
            );
        let system_proxy = self.system_proxy_row(air, p, window, cx);
        let anon = self.anon_row(p, window, cx);
        let intake = ui::Group::new(L("Proxy and anonymity", "Прокси и анонимность"))
            .intake(air)
            .icon("glasses")
            .about(L(
                "How to hide from others where your downloads go",
                "Как скрыть от других, куда идут ваши загрузки",
            ))
            .row(proxy)
            .row(system_proxy)
            .row(anon);

        // By how often people need them: the proxy first.
        div()
            .flex()
            .flex_col()
            .child(intake.build(p))
            .child(lists.build(p))
            .child(banned.build(p))
    }

    /// «Папки слежения» of Downloads. The app keeps the folders in `watch_dirs` with
    /// the first also in `watch_dir` (the demo keeps the first apart): the list is both, without
    /// repeats, and a change saves the whole list both ways. The folders, their options and what
    /// happens to the .torrent file depend on the switch: dimmed and inert while it is off.
    pub(super) fn watch_folders(
        &mut self,
        app: &AppSettings,
        s: &EngineSettings,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Group {
        let dirs = watched(app);
        let on = app.watch_enabled;
        let words = "watch watched folder folders слежение папка папки";
        let switch = ui::switch_row(
            "set-watch-on",
            on,
            L(
                "Watch folders",
                "Следить за папками",
            ),
            p,
            window,
            cx,
        )
        .hint(L(
            "A new .torrent in one of these folders is added by itself and starts downloading, to the download folder or as that folder says.",
            "Новый .torrent, появившийся в\u{a0}такой папке, сам добавится и начнёт качаться в\u{a0}папку загрузок или туда, куда задано у\u{a0}папки",
        ))
        .keywords(words)
        .help(Term::Watch)
        .on_click(cx.listener(|this, _, _, cx| {
            this.edit_app(cx, |a| a.watch_enabled = !a.watch_enabled)
        }))
        .changed(
            on != defaults::WATCH_ENABLED,
            cx.listener(|this, _, _, cx| {
                this.edit_app(cx, |a| a.watch_enabled = defaults::WATCH_ENABLED)
            }),
        );
        let count = dirs.len() as u64;
        let list = ui::Row::new("set-watch-list", L("Folders", "Папки"))
            .hint(if dirs.is_empty() {
                L("No folders yet.", "Папок пока нет").to_owned()
            } else {
                tr(
                    format!(
                        "{count} {}. Each can have options of its own: where to download, a category, the layout, paused.",
                        plural(count, ["folder", "folders"], ["", "", ""])
                    ),
                    format!(
                        "{count} {}. У\u{a0}каждой могут быть свои настройки: куда качать, категория, раскладка, пауза",
                        plural(count, ["", ""], ["папка", "папки", "папок"])
                    ),
                )
            })
            .keywords(words)
            .sub(on)
            .control(
                ui::button("set-watch-add", Some("folder-plus"), L("Add folder…", "Добавить папку…"), p)
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.pick_path(true, cx, |this, f, cx| {
                            let Some(app) = this.app(cx) else { return };
                            let mut dirs = watched(&app);
                            if dirs.iter().any(|d| same_path(d, &f)) {
                                this.toast_info(
                                    L("This folder is already watched", "За этой папкой уже следим"),
                                    cx,
                                );
                                return;
                            }
                            dirs.push(f);
                            this.edit_app(cx, |a| set_watched(a, dirs));
                        });
                    })),
            );
        let mut g = ui::Group::new(L("Watched folders", "Папки слежения"))
            .intake(self.air_on(cx))
            .row(switch)
            .rows([list]);
        for (i, d) in dirs.iter().enumerate() {
            let label = tr(
                format!("Stop watching {d}"),
                format!("Перестать следить за {d}"),
            );
            // The folder, then its own options under it (`watch_opts.rs`).
            let options = self.watch_options(i, d, s, p, window, cx);
            let folder = ui::Row::new(SharedString::from(format!("set-watch-{i}")), d.clone())
                .mono()
                .keywords(words)
                .below(options)
                .sub(on)
                .control(
                    ui::acts().child(
                        ui::x_btn(
                            SharedString::from(format!("set-watch-del-{i}")),
                            "trash",
                            label,
                            p,
                        )
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.edit_app(cx, |a| {
                                let mut dirs = watched(a);
                                if i < dirs.len() {
                                    dirs.remove(i);
                                }
                                set_watched(a, dirs);
                            })
                        })),
                    ),
                );
            g = g.rows([folder]);
        }
        g.rows([self.watch_after(s, on, p, cx)])
    }

    /// «Категории» of Downloads: a row for each category with its folder, and a row
    /// to add one.
    pub(super) fn categories(
        &mut self,
        list: &[Category],
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Group {
        let words = "category categories категория категории";
        let mut g = ui::Group::new(L("Categories", "Категории")).intake(self.air_on(cx));
        for (i, c) in list.iter().enumerate() {
            let name = c.name.clone();
            let folder_line: SharedString = c
                .folder
                .clone()
                .unwrap_or_else(|| L("Saved to the download folder", "В\u{a0}папку загрузок").to_owned())
                .into();
            if let Some((_, error)) = self.cat_rename.clone().filter(|(n, _)| *n == name) {
                let state = self.field(Key::CatRename, None, &name, window, cx);
                let focus = state.read(cx).focus_handle(cx);
                let focused = focus.is_focused(window);
                let name_box =
                    ui::text_box(&state, focus.clone(), focused, error.is_some(), Some(230.), p)
                        // Esc drops the new name here, not the whole of Settings.
                        .on_action(cx.listener(|this, _: &crate::app::CloseTop, _, cx| {
                            this.cat_rename = None;
                            cx.notify();
                        }));
                g = g.row(
                    ui::Row::new(SharedString::from(format!("set-cat-{i}")), name)
                        .hint(folder_line)
                        .error(error)
                        .keywords(words)
                        .focus_on_label(focus)
                        .control(name_box),
                );
                continue;
            }
            let open = self.cat_page.open.as_deref() == Some(name.as_str());
            let mut acts = ui::acts().child(
                ui::x_btn(
                    SharedString::from(format!("set-cat-opts-{i}")),
                    if open { "chevron-up" } else { "settings-2" },
                    if open {
                        tr(format!("Close the options of {name}"), format!("Закрыть параметры «{name}»"))
                    } else {
                        tr(
                            format!("Options of {name}: limits, folder for unfinished files, names it takes"),
                            format!("Параметры «{name}»: пределы, папка для недокачанного, какие торренты забирает"),
                        )
                    },
                    p,
                )
                .on_click({
                    let name = name.clone();
                    cx.listener(move |this, _, _, cx| this.toggle_cat_rules(&name, cx))
                }),
            );
            if i > 0 {
                acts = acts.child(
                    ui::x_btn(
                        SharedString::from(format!("set-cat-up-{i}")),
                        "arrow-up",
                        tr(
                            format!("Move {name} up: it wins when several categories take a new torrent"),
                            format!("Поднять «{name}»: она важнее, если новый торрент подходит нескольким категориям"),
                        ),
                        p,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| this.move_category_up(i, cx))),
                );
            }
            acts = acts.child(
                ui::x_btn(
                    SharedString::from(format!("set-cat-ren-{i}")),
                    "pencil",
                    tr(
                        format!("Rename {name}"),
                        format!("Переименовать «{name}»"),
                    ),
                    p,
                )
                .on_click({
                    let name = name.clone();
                    cx.listener(move |this, _, window, cx| {
                        this.start_cat_rename(name.clone(), window, cx)
                    })
                }),
            );
            acts = acts.child(
                ui::x_btn(
                    SharedString::from(format!("set-cat-dir-{i}")),
                    "folder",
                    tr(
                        format!("Choose a folder for {name}"),
                        format!("Выбрать папку для «{name}»"),
                    ),
                    p,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.pick_path(true, cx, move |this, f, cx| {
                        this.edit_categories(cx, |l| {
                            if let Some(c) = l.get_mut(i) {
                                c.folder = Some(f);
                            }
                        })
                    });
                })),
            );
            if c.folder.is_some() {
                acts = acts.child(
                    ui::x_btn(
                        SharedString::from(format!("set-cat-nodir-{i}")),
                        "x",
                        tr(
                            format!("Save {name} to the download folder"),
                            format!("Сохранять «{name}» в папку загрузок"),
                        ),
                        p,
                    )
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit_categories(cx, |l| {
                            if let Some(c) = l.get_mut(i) {
                                c.folder = None;
                            }
                        })
                    })),
                );
            }
            acts = acts.child(
                ui::x_btn(
                    SharedString::from(format!("set-cat-del-{i}")),
                    "trash",
                    tr(
                        format!("Remove category {name}"),
                        format!("Удалить категорию «{name}»"),
                    ),
                    p,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_categories(cx, |l| {
                        if i < l.len() {
                            l.remove(i);
                        }
                    })
                })),
            );
            g = g.row(
                ui::Row::new(SharedString::from(format!("set-cat-{i}")), c.name.clone())
                    .hint(rules_line(c, folder_line))
                    .keywords(words)
                    .control(acts),
            );
            if open && let Some(s) = self.engine(cx) {
                let rows = self.category_rule_rows(c, &s, p, window, cx);
                g = g.rows(rows);
            }
        }

        let state = self.field(Key::CatName, None, L("New category", "Новая категория"), window, cx);
        let focus = state.read(cx).focus_handle(cx);
        let name_box = ui::text_box(
            &state,
            focus.clone(),
            focus.is_focused(window),
            self.cat_error.is_some(),
            Some(170.),
            p,
        );
        let folder_label = match &self.cat_folder {
            Some(f) => leaf(f).to_owned(),
            None => L("Folder…", "Папка…").to_owned(),
        };
        let folder_tip = self.cat_folder.clone().unwrap_or_else(|| {
            L(
                "Optional: where its downloads go",
                "Необязательно: куда сохранять её загрузки",
            )
            .to_owned()
        });
        let mut add = div()
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(6.))
            .child(name_box)
            .child(
                ui::button("set-cat-folder", Some("folder"), folder_label, p)
                    .max_w(px(180.))
                    .overflow_hidden()
                    .tooltip(crate::views::dialogs::tip(folder_tip))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.pick_path(true, cx, |this, f, cx| {
                            this.cat_folder = Some(f);
                            cx.notify();
                        });
                    })),
            );
        if self.cat_folder.is_some() {
            add = add.child(
                ui::x_btn(
                    "set-cat-folder-off",
                    "x",
                    L("Don't use a folder of its own", "Без своей папки"),
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.cat_folder = None;
                    cx.notify();
                })),
            );
        }
        add = add.child(
            ui::button("set-cat-add", Some("plus"), L("Add", "Добавить"), p)
                .on_click(cx.listener(|this, _, window, cx| this.add_category(window, cx))),
        );
        g.row(
            ui::Row::new("set-cat-new", L("New category", "Новая категория"))
                .hint(L(
                    "With a folder, its new downloads are saved there.",
                    "Если задать папку, её новые загрузки сохраняются туда",
                ))
                .error(self.cat_error.clone())
                .keywords(words)
                .focus_on_label(focus)
                .control(add),
        )
    }

    /// The categories as they are now, with some changed.
    pub(super) fn edit_categories(&mut self, cx: &mut Context<Self>, edit: impl FnOnce(&mut Vec<Category>)) {
        let Some(s) = self.engine(cx) else { return };
        let mut next = s.categories.clone();
        edit(&mut next);
        self.send_categories(s.categories, next, cx);
    }

    /// Saves the list `new`. «Отменить» puts back what differs from `old`: a category removed
    /// comes back with its torrents.
    pub(super) fn send_categories(&mut self, old: Vec<Category>, new: Vec<Category>, cx: &mut Context<Self>) {
        if old == new {
            return;
        }
        let filed = self.filed(&old, &new, cx);
        let (next, shown) = (new.clone(), new.clone());
        self.change_engine(
            L(
                "Couldn't save the categories",
                "Не удалось сохранить категории",
            ),
            cx,
            move |s| s.categories = shown.clone(),
            move |b| b.set_categories(next),
            move |this, cx| {
                let Some(s) = this.engine(cx) else { return };
                let back = categories_back(&s.categories, &new, &old);
                let (next, shown) = (back.clone(), back);
                this.change_engine(
                    L(
                        "Couldn't save the categories",
                        "Не удалось сохранить категории",
                    ),
                    cx,
                    move |s| s.categories = shown.clone(),
                    move |b| b.restore_categories(next, filed),
                    |_, _| {},
                );
            },
        );
    }

    /// The torrents of the categories that go or get another folder between `old` and `new`,
    /// as they are filed now.
    fn filed(&self, old: &[Category], new: &[Category], cx: &Context<Self>) -> Vec<Filed> {
        let gone: Vec<&str> = old
            .iter()
            .filter(|c| !new.contains(c))
            .map(|c| c.name.as_str())
            .collect();
        let inside = |c: &str| {
            gone.iter()
                .any(|g| c.strip_prefix(g).is_some_and(|r| r.is_empty() || r.starts_with('/')))
        };
        let m = self.model.read(cx);
        m.snap
            .iter()
            .flat_map(|s| s.torrents.iter())
            .filter_map(|t| {
                let category = t.category.clone().filter(|c| inside(c))?;
                Some(Filed {
                    info_hash: t.info_hash.clone(),
                    category,
                    auto_tmm: t.auto_tmm,
                })
            })
            .collect()
    }

    /// The pencil: the category's name becomes a box holding it, all of it selected.
    fn start_cat_rename(&mut self, name: String, window: &mut Window, cx: &mut Context<Self>) {
        let state = self.field(Key::CatRename, None, &name, window, cx);
        self.cat_rename = Some((name.clone(), None));
        state.update(cx, |s, cx| {
            s.set_value(name, window, cx);
            s.focus(window, cx);
            s.select_all(window, cx);
        });
        cx.notify();
    }

    /// Enter in the pencil's box: the name is checked, then the category, its torrents, the
    /// watched folders and the RSS rules take it.
    pub(super) fn rename_typed(&mut self, cx: &mut Context<Self>) {
        let (Some((from, _)), Some(s)) = (self.cat_rename.clone(), self.engine(cx)) else {
            return;
        };
        let to = self.text_of(Key::CatRename, cx).trim().to_owned();
        let error = if to.is_empty() {
            Some(L("Type a name for the category.", "Введите название категории.").to_owned())
        } else if s
            .categories
            .iter()
            .any(|c| c.name != from && c.name.to_lowercase() == to.to_lowercase())
        {
            Some(tr(
                format!("There is already a category “{to}”."),
                format!("Категория «{to}» уже есть."),
            ))
        } else {
            None
        };
        if error.is_some() {
            self.cat_rename = Some((from, error));
            cx.notify();
            return;
        }
        self.cat_rename = None;
        ui::touch(to.clone().into());
        self.rename_category(from, to, cx);
        cx.notify();
    }

    pub(super) fn rename_category(&mut self, from: String, to: String, cx: &mut Context<Self>) {
        if from == to {
            return;
        }
        let (f, t) = (from.clone(), to.clone());
        self.change_engine(
            L(
                "Couldn't rename the category",
                "Не удалось переименовать категорию",
            ),
            cx,
            {
                let (f, t) = (from.clone(), to.clone());
                move |s| {
                    for c in &mut s.categories {
                        bolttorrent_core::adding::rename_in(&mut c.name, &f, &t);
                    }
                    for c in s.adding.watch.iter_mut().filter_map(|w| w.category.as_mut()) {
                        bolttorrent_core::adding::rename_in(c, &f, &t);
                    }
                }
            },
            move |b| b.rename_category(&f, &t),
            move |this, cx| this.rename_category(to, from, cx),
        );
    }

    /// Adds the typed category; the line empties when the engine took it.
    pub(super) fn add_category(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(s) = self.engine(cx) else { return };
        let n = self.text_of(Key::CatName, cx).trim().to_owned();
        if n.is_empty() {
            self.cat_error = Some(
                L(
                    "Type a name for the new category.",
                    "Введите название новой категории.",
                )
                .to_owned(),
            );
            cx.notify();
            return;
        }
        if s.categories
            .iter()
            .any(|c| c.name.to_lowercase() == n.to_lowercase())
        {
            self.cat_error = Some(tr(
                format!("There is already a category “{n}”."),
                format!("Категория «{n}» уже есть."),
            ));
            cx.notify();
            return;
        }
        self.cat_error = None;
        let category = Category::new(n, self.cat_folder.clone());
        let mut next = s.categories.clone();
        next.push(category.clone());
        ui::touch(L("New category", "Новая категория").into());
        let shown = next.clone();
        let undo = category.clone();
        let saved = self.model.update(cx, |m, cx| {
            m.save_engine_settings(
                Lane::Settings,
                L(
                    "Couldn't save the categories",
                    "Не удалось сохранить категории",
                ),
                move |s| s.categories = shown.clone(),
                move |b| b.set_categories(next),
                cx,
            )
        });
        let this = cx.weak_entity();
        let mut win = window.to_async(cx);
        self.saved_when(
            async move {
                let ok = saved.ok().await;
                if ok {
                    let _ = this.update_in(&mut win, |this, window, cx| {
                        this.cat_folder = None;
                        if let Some(f) = this.fields.get(&Key::CatName) {
                            f.state.update(cx, |s, cx| s.set_value("", window, cx));
                        }
                        cx.notify();
                    });
                }
                ok
            },
            move |this, cx| this.edit_categories(cx, move |l| l.retain(|c| *c != undo)),
            cx,
        );
        cx.notify();
    }
}

/// The list `now` with what a change made of `old` into `new` taken back: a category it
/// removed returns to its place, one it added goes, a folder it changed is the old one.
fn categories_back(now: &[Category], new: &[Category], old: &[Category]) -> Vec<Category> {
    let named = |l: &[Category], n: &str| l.iter().find(|c| c.name == n).cloned();
    let mut out: Vec<Category> = now
        .iter()
        .filter(|c| named(old, &c.name).is_some() || named(new, &c.name).is_none())
        .map(|c| match (named(old, &c.name), named(new, &c.name)) {
            (Some(o), Some(n)) if o != n => o,
            _ => c.clone(),
        })
        .collect();
    for (i, o) in old.iter().enumerate() {
        if named(new, &o.name).is_none() && named(&out, &o.name).is_none() {
            out.insert(i.min(out.len()), o.clone());
        }
    }
    out
}

/// The watched folders: `watch_dir` first, then `watch_dirs`, without empties or repeats.
fn watched(app: &AppSettings) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for d in std::iter::once(&app.watch_dir).chain(app.watch_dirs.iter()) {
        if !d.is_empty() && !out.iter().any(|x| same_path(x, d)) {
            out.push(d.clone());
        }
    }
    out
}

/// Stores the list both ways: the first in `watch_dir`, all of them in `watch_dirs`.
fn set_watched(app: &mut AppSettings, dirs: Vec<String>) {
    app.watch_dir = dirs.first().cloned().unwrap_or_default();
    app.watch_dirs = dirs;
}
