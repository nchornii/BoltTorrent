//! How «Создать .torrent» is drawn: the form for a tracker, what was made, and the buttons at the foot.

use super::*;

impl CreateView {
    /// What both ways begin with: the switch between them and the box of what is chosen.
    pub(super) fn render_what(&self, p: &theme::Palette, cx: &mut Context<Self>) -> Div {
        let button = |id: &'static str, label: &'static str, folder: bool, cx: &mut Context<Self>| {
            btn(id, Btn::Ghost, Size::Sm, None, label, false, p)
                .on_click(cx.listener(move |this, _, _, cx| this.pick(folder, cx)))
                .into_any_element()
        };
        let what = folder_box(
            self.errors.path.as_ref().map(|_| false),
            if self.path.is_empty() {
                L("Nothing chosen", "Ничего не выбрано").to_owned()
            } else {
                self.path.clone()
            },
            self.errors.path.clone().or_else(|| self.weight_words()).map(Into::into),
            vec![
                button("cr-folder", L("Choose folder…", "Выбрать папку…"), true, cx),
                button("cr-file", L("Choose file…", "Выбрать файл…"), false, cx),
            ],
            p,
        )
        .mb_0();
        let label = match self.way {
            Way::Link => L("What to share", "Чем поделиться"),
            Way::Tracker => L("What to seed", "Что раздавать"),
        };
        div()
            .col()
            .child(self.render_ways(p, cx))
            .child(field(label, what, p))
    }

    /// What both ways end with: how far it is, or why nothing came of it.
    pub(super) fn render_state(&self, p: &theme::Palette) -> Vec<Div> {
        let failed = self.errors.form.clone();
        let failed = failed.map(|e| div().mt(px(12.)).child(note(false, e, p)));
        self.busy_line(p).into_iter().chain(failed).collect()
    }

    /// How far the hashing got.
    fn busy_line(&self, p: &theme::Palette) -> Option<Div> {
        let text = match self.progress {
            _ if !self.busy => return None,
            Some((done, total)) => {
                let share = percent(done as f64 / total.max(1) as f64);
                let total = bytes(total);
                Lf!("Reading the files: {share} of {total}", "Читаем файлы: {share} из {total}")
            }
            None => L("Getting ready…", "Готовимся…").to_owned(),
        };
        Some(wait("cr-spin", text, p))
    }

    /// The magnet link of a torrent that is in the list, for its button.
    pub(super) fn fetch_link(&mut self, hash: String, cx: &mut Context<Self>) {
        let call = self.model.read(cx).backend().magnet_link(&hash);
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let link = call.await.ok();
            let _ = this.update(cx, |this, cx| {
                this.link = link;
                cx.notify();
            });
        })
        .detach();
    }

    pub(super) fn render_done(&self, done: &Created, p: &theme::Palette) -> AnyElement {
        let made = Self::made_line(done, p);
        match &done.seed_error {
            Some(_) => div()
                .col()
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
                    .rest()
                    .col()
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

    /// The form of a .torrent for a tracker: its name, the trackers, and the rare rest behind «Ещё».
    pub(super) fn render_form(
        &mut self,
        air_on: bool,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(i) = &self.inputs else {
            return div().into_any_element();
        };
        let (name_s, trackers_s, comment_s) =
            (i.name.clone(), i.trackers.clone(), i.comment.clone());
        let (seeds_s, source_s) = (i.web_seeds.clone(), i.source.clone());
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
        let name_focused = name_s.focus_handle(cx).contains_focused(window, cx);
        let tr_focused = trackers_s.focus_handle(cx).contains_focused(window, cx);
        let cm_focused = comment_s.focus_handle(cx).contains_focused(window, cx);
        let name_box = input_frame(name_focused, false, p)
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
        let trackers_box = input_frame(tr_focused, self.errors.trackers.is_some(), p).child(
            Textarea::new(&trackers_s)
                .appearance(false)
                .bordered(false)
                .font_family(theme::font_mono())
                .text(13., 19.)
                .h(px(2.4 * 19. + 16.)),
        );
        let trackers_box = trackers_box.debug_selector(|| "cr-trackers".into());
        let comment_box = input_frame(cm_focused, false, p)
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
            input_frame(s.focus_handle(cx).contains_focused(window, cx), bad, p)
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
            p,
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
                p,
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
                p,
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
            p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            Rc::new(|this: &mut Self, i, _, cx| {
                this.piece = i;
                cx.notify();
            }),
            self.menus.open == Some("cr-piece"),
        );
        let mut form = self
            .render_what(p, cx)
            .child(field(L("Name", "Название"), name_box, p))
            .child(field(
                L(
                    "Trackers, one per line; an empty line starts the next tier",
                    "Трекеры по одному в строке; пустая строка начинает следующий уровень",
                ),
                trackers_box,
                p,
            ));
        form = match &self.errors.trackers {
            Some(e) => form.child(field_err(e.clone(), p)),
            None => form.child(hint(
                L(
                    "For a private tracker, use the announce URL from its rules. After posting, still download the .torrent from your post's page: it holds your personal key.",
                    "Для закрытого трекера укажите адрес анонса из его правил. После публикации всё равно скачайте .torrent со страницы своей раздачи: в нём ваш личный ключ.",
                ),
                p,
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
                        p,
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
                    .row(10.)
                    .child(
                        check(
                            "cr-seed",
                            self.seed,
                            false,
                            L(
                                "Seed it right away from where the files are",
                                "Сразу раздавать оттуда, где лежат файлы",
                            ),
                            p,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.seed = !this.seed;
                            cx.notify();
                        })),
                    )
                    .children(net),
            )
            .child(
                more_line("cr-more", self.more, &self.more_said(cx), p).on_click(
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
                        .child(field(L("Format", "Формат"), formats, p))
                        .child(field(L("Piece size", "Размер куска"), pieces, p))
                        .when_some(align, |d, align| {
                            d.child(field(
                                L("Align files to pieces", "Выравнивать файлы по кускам"),
                                align,
                                p,
                            ))
                        }),
                )
                .child(field(
                    L(
                        "Web seeds: HTTP mirrors of the files, separated by spaces",
                        "Веб-сиды: HTTP-зеркала файлов через пробел",
                    ),
                    seeds_box,
                    p,
                ))
                .children(self.errors.web_seeds.clone().map(|e| field_err(e, p)))
                .child(
                    div()
                        .flex()
                        .gap(px(12.))
                        .child(field(L("Comment", "Комментарий"), comment_box, p).flex_1())
                        .child(field(L("Source", "Источник"), source_box, p).w(px(170.))),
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
                            p,
                        )
                        .on_click(cx.listener(|this, _, _, cx| {
                            this.ignore_dotfiles = !this.ignore_dotfiles;
                            cx.notify();
                        })),
                    ),
                );
        }
        form.children(self.render_state(p)).into_any_element()
    }

    /// The buttons at the foot: of what was made, else of what is to be.
    pub(super) fn footer(&self, link: bool, p: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let busy = self.busy;
        if self.done.as_ref().is_some_and(|d| link && d.seed_error.is_none()) {
            vec![
                btn(
                    "cr-save",
                    Btn::Quiet,
                    Size::Md,
                    None,
                    L("Save .torrent…", "Сохранить .torrent…"),
                    false,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| this.save_made(cx)))
                .into_any_element(),
                div().flex_1().into_any_element(),
                btn(
                    "cr-show-made",
                    Btn::Ghost,
                    Size::Md,
                    None,
                    L("Show in the list", "Показать в списке"),
                    false,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| this.show_made(cx)))
                .into_any_element(),
                self.copy_button(true, p, cx),
            ]
        } else if let Some(done) = &self.done {
            let sum = {
                let pieces = count(
                    done.pieces as u64,
                    ["piece", "pieces"],
                    ["кусок", "куска", "кусков"],
                );
                let size = bytes(done.piece_length);
                Lf!("Done: {pieces} of {size}", "Готово: {pieces} по {size}")
            };
            let file = done.file.clone();
            vec![
                div()
                    .flex_1()
                    .text_size(theme::fs(13.))
                    .text_color(p.text_2)
                    .child(sum)
                    .into_any_element(),
                if self.link.is_some() {
                    self.copy_button(false, p, cx)
                } else {
                    div().into_any_element()
                },
                btn(
                    "cr-show",
                    Btn::Ghost,
                    Size::Md,
                    Some(glyph::FOLDER_OPEN),
                    L("Show file", "Показать файл"),
                    false,
                    p,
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
                    L("Done", "Готово"),
                    false,
                    p,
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
                    p,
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
                    Size::Md,
                    Some(if link { glyph::LINK } else { glyph::CREATE }),
                    match (busy, link) {
                        (true, _) => L("Creating…", "Создаём…"),
                        (false, true) => L("Create the link", "Создать ссылку"),
                        (false, false) => L("Create .torrent", "Создать .torrent"),
                    },
                    busy,
                    p,
                )
                .debug_selector(|| "cr-go".into())
                .when(!busy, |b| {
                    b.on_click(cx.listener(|this, _, _, cx| this.press_main(cx)))
                })
                .into_any_element(),
            ]
        }
    }
}
