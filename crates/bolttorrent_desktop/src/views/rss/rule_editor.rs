//! The RSS rule list, live preview and rule editor.
use super::*;
use bolttorrent_services::NO_FEEDS;

impl RssView {
    pub(super) fn render_rules(&self, window: &mut Window, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let Some(rules) = &self.rules else {
            return wait(
                "rss-rwait",
                L("Reading the rules\u{2026}", "Читаем правила\u{2026}"),
                p,
            )
            .into_any_element();
        };
        if rules.is_empty() {
            return empty_state(
                glyph::FILTER,
                L("No rules yet", "Правил пока нет"),
                L(
                    "A rule downloads new feed items whose titles match it, while BoltTorrent runs.",
                    "Правило само скачивает новые записи лент с подходящим названием, пока BoltTorrent работает.",
                ),
                Some(
                    div()
                        .flex()
                        .gap(px(8.))
                        .child(
                            btn(
                                "rr-empty-add",
                                Btn::Primary,
                                Size::Md,
                                Some(glyph::ADD),
                                L("Add rule", "Добавить правило"),
                                false,
                                p,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.add_rule(cx))),
                        )
                        .child(
                            btn(
                                "rr-empty-import",
                                Btn::Ghost,
                                Size::Md,
                                Some(glyph::IMPORT),
                                L(
                                    "Import from qBittorrent\u{2026}",
                                    "Загрузить из qBittorrent\u{2026}",
                                ),
                                false,
                                p,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.import_rules(cx))),
                        )
                        .into_any_element(),
                ),
                p,
            )
            .into_any_element();
        }

        // `.rr-list`
        let mut list = div().flex().flex_col().gap(px(2.));
        let hover = p.raise;
        for (i, r) in rules.iter().enumerate() {
            let on = self.rule_id.as_deref() == Some(r.id.as_str());
            let bad = self.rule_err.get(&r.id).is_some_and(RuleErr::any);
            let id = r.id.clone();
            let name = match r.name.trim() {
                "" => L("Unnamed rule", "Правило без названия").to_owned(),
                n => n.to_owned(),
            };
            let small = rule_line(r);
            list = list.child(
                div()
                    .id(("rr-item", i))
                    .relative()
                    .w_full()
                    .flex()
                    .flex_col()
                    .py(px(7.))
                    .pr(px(26.))
                    .pl(px(8.))
                    .rounded(theme::r(8.))
                    .border_l_2()
                    .border_color(if on {
                        p.k
                    } else {
                        gpui_kit::transparent_black()
                    })
                    .cursor_pointer()
                    .map(|d| {
                        if on {
                            d.bg(p.raise_3)
                        } else {
                            let press = p.raise_3;
                            d.hover(move |s| s.bg(hover)).active(move |s| s.bg(press))
                        }
                    })
                    .tooltip(tip(name.clone()))
                    .child(feed_name(&name, !r.enabled, p))
                    .child(
                        div()
                            .truncate()
                            .font_family(theme::font_mono())
                            .text_size(theme::fs(12.))
                            .line_height(theme::fs(16.))
                            .text_color(p.text_3)
                            .child(small),
                    )
                    .when(bad, |d| {
                        d.child(
                            div()
                                .absolute()
                                .right(px(8.))
                                .top(px(10.))
                                .text_color(p.red)
                                .child(glyph_el(glyph::WARNING, 12.)),
                        )
                    })
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.rule_id = Some(id.clone());
                        cx.notify();
                    })),
            );
        }
        let left = div()
            .relative()
            .w(px(220.))
            .flex_shrink_0()
            .min_h_0()
            .flex()
            .flex_col()
            .child(
                div()
                    .id("rr-list")
                    .track_scroll(&self.rules_scroll)
                    .key_scroll(&self.rules_scroll)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex()
                    .flex_col()
                    .gap(px(8.))
                    .child(list)
                    .child(
                        div().flex().child(
                            btn(
                                "rr-add",
                                Btn::Ghost,
                                Size::Sm,
                                Some(glyph::ADD),
                                L("Add rule", "Добавить правило"),
                                false,
                                p,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.add_rule(cx))),
                        ),
                    )
                    .child(
                        div()
                            .mt(px(4.))
                            .flex()
                            .flex_col()
                            .gap(px(2.))
                            .child(small_hint(
                                L("qBittorrent's rule files", "Файлы правил qBittorrent"),
                                p,
                            ))
                            .child(
                                div()
                                    .flex()
                                    .flex_wrap()
                                    .gap(px(4.))
                                    .child(
                                        btn(
                                            "rr-import",
                                            Btn::Quiet,
                                            Size::Sm,
                                            Some(glyph::IMPORT),
                                            L("Import\u{2026}", "Импорт\u{2026}"),
                                            false,
                                            p,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| this.import_rules(cx)),
                                        ),
                                    )
                                    .child(
                                        btn(
                                            "rr-export",
                                            Btn::Quiet,
                                            Size::Sm,
                                            Some(glyph::EXPORT),
                                            L("Export\u{2026}", "Экспорт\u{2026}"),
                                            false,
                                            p,
                                        )
                                        .on_click(
                                            cx.listener(|this, _, _, cx| this.export_rules(cx)),
                                        ),
                                    ),
                            ),
                    ),
            )
            .children(scroll_thumb(&self.rules_scroll, p.line_2));
        let right = match self.rule() {
            Some(r) => self.render_editor(r.clone(), window, p, cx),
            None => div()
                .mt(px(8.))
                .text_size(theme::fs(12.))
                .line_height(theme::fs(17.))
                .text_color(p.text_3)
                .child(L("Choose a rule on the left.", "Выберите правило слева."))
                .into_any_element(),
        };
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .gap(px(18.))
            .child(left)
            .child(right)
            .into_any_element()
    }

    /// `.rr-ed`: the chosen rule.
    fn render_editor(
        &self,
        rule: RssRule,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let Some(i) = &self.inputs else {
            return div().into_any_element();
        };
        let errors = self.rule_err.get(&rule.id).cloned().unwrap_or_default();
        let feeds = self.feeds.clone().unwrap_or_default();
        let cats: Vec<Category> = self
            .model
            .read(cx)
            .snap
            .as_deref()
            .map(|s| s.settings.categories.clone())
            .unwrap_or_default();
        let some = !rule.feeds.is_empty();
        let must_err = errors
            .must
            .clone()
            .or_else(|| expr_error(&rule.must_contain, rule.use_regex));
        let not_err = errors
            .not
            .clone()
            .or_else(|| expr_error(&rule.must_not_contain, rule.use_regex));
        let ep_err = errors
            .episodes
            .clone()
            .or_else(|| episode_error(&rule.episode_filter));
        let cat = cats
            .iter()
            .find(|c| Some(&c.name) == rule.category.as_ref())
            .cloned();
        let unknown_cat = rule.category.clone().filter(|_| cat.is_none());
        let focused = |s: &Entity<InputState>, cx: &mut Context<Self>| {
            s.focus_handle(cx).contains_focused(window, cx)
        };
        let (f_name, f_must, f_not) = (
            focused(&i.name, cx),
            focused(&i.must, cx),
            focused(&i.not, cx),
        );
        let (f_ep, f_days, f_tags) = (
            focused(&i.episodes, cx),
            focused(&i.days, cx),
            focused(&i.tags, cx),
        );

        let mut ed = div()
            .id("rr-ed")
            .track_scroll(&self.ed_scroll)
            .key_scroll(&self.ed_scroll)
            .flex_1()
            .min_w_0()
            .min_h_0()
            .overflow_y_scroll()
            .pt(px(0.))
            .pr(px(6.))
            .pb(px(12.))
            .pl(px(2.))
            .flex()
            .flex_col();

        // Name
        ed = ed
            .child(
                ed_field(
                    L("Name", "Название"),
                    text_box(&i.name, f_name, errors.name.is_some(), false, p),
                    p,
                )
                .mt_0(),
            )
            .when_some(errors.name.clone(), |d, e| {
                d.child(field_err(e, p).mt(px(4.)))
            });
        let enabled = rule.enabled;
        ed = ed.child(
            div().mt(px(10.)).flex().child(
                check(
                    "rr-enabled",
                    enabled,
                    false,
                    L(
                        "On: download new matches by itself",
                        "Включено: само скачивать новые совпадения",
                    ),
                    p,
                )
                .text_size(theme::fs(13.))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_rule(cx, |r| {
                        r.enabled = !enabled;
                        true
                    })
                })),
            ),
        );

        // Feeds: all or chosen
        let first_feed: Vec<String> = feeds.iter().take(1).map(|f| f.id.clone()).collect();
        let seg = div()
            .flex()
            .gap(px(2.))
            .p(px(3.))
            .rounded(theme::r(8.))
            .bg(p.raise_2)
            .child(
                seg_btn("rr-seg-all", L("All feeds", "Все ленты"), !some, p).on_click(cx.listener(
                    |this, _, _, cx| {
                        this.edit_rule(cx, |r| {
                            let changed = !r.feeds.is_empty();
                            r.feeds.clear();
                            changed
                        })
                    },
                )),
            )
            .child({
                let b = seg_btn("rr-seg-some", L("Chosen feeds", "Выбранные"), some, p);
                if first_feed.is_empty() && !some {
                    // Nothing to choose from yet: it says so instead of doing nothing.
                    b.opacity(0.45).cursor_default().tooltip(tip(L(
                        "Add a feed on the left first",
                        "Сначала добавьте ленту слева",
                    )))
                } else {
                    b.on_click(cx.listener(move |this, _, _, cx| {
                        let first = first_feed.clone();
                        this.edit_rule(cx, move |r| {
                            if !r.feeds.is_empty() {
                                return false;
                            }
                            r.feeds = first;
                            !r.feeds.is_empty()
                        })
                    }))
                }
            });
        let mut feeds_field = ed_field(L("Feeds", "Ленты"), div().flex().child(seg), p);
        if some {
            if let Some(note) = feeds_note(&rule, &feeds) {
                feeds_field = feeds_field
                    .child(div().text_size(theme::fs(12.)).text_color(p.text_2).child(note));
            }
            let mut boxes = div()
                .flex()
                .flex_wrap()
                .gap_x(px(18.))
                .gap_y(px(8.))
                .pt(px(4.))
                .px(px(2.))
                .text_size(theme::fs(13.))
                .text_color(p.text);
            for (n, f) in feeds.iter().enumerate() {
                let on = rule.feeds.contains(&f.id);
                let last = on && rule.feeds.len() == 1;
                let id = f.id.clone();
                boxes = boxes.child(
                    check(
                        SharedString::from(format!("rr-feed-{n}")),
                        on,
                        false,
                        f.name.clone(),
                        p,
                    )
                    // The only feed left cannot be unticked; it looks ticked, not off, and says
                    // why it does not answer.
                    .when(last, |d| {
                        d.cursor_default().tooltip(tip(L(
                            "A rule needs at least one feed; for every feed pick All feeds",
                            "Правилу нужна хотя бы одна лента; для всех — «Все ленты»",
                        )))
                    })
                    .when(!last, |d| {
                        d.on_click(cx.listener(move |this, _, _, cx| {
                            let id = id.clone();
                            this.edit_rule(cx, move |r| {
                                if on {
                                    r.feeds.retain(|x| *x != id);
                                } else {
                                    r.feeds.retain(|x| x != NO_FEEDS);
                                    r.feeds.push(id);
                                }
                                true
                            })
                        }))
                    }),
                );
            }
            feeds_field = feeds_field.child(boxes);
        }
        ed = ed.child(feeds_field);

        // Must contain / must not contain
        ed = ed.child(ed_field(
            L("Must contain", "Должно содержать"),
            text_box(&i.must, f_must, must_err.is_some(), true, p),
            p,
        ));
        ed = ed.child(match &must_err {
            Some(e) => field_err(e.clone(), p).mt(px(4.)),
            None if rule.must_contain.trim().is_empty() => small_hint(
                L(
                    "Empty: every new item of these feeds matches.",
                    "Пусто: подходит каждая новая запись этих лент.",
                ),
                p,
            )
            .text_color(p.amber),
            None if rule.use_regex => small_hint(
                L(
                    "A regular expression, any case.",
                    "Регулярное выражение, регистр не важен.",
                ),
                p,
            ),
            None => small_hint(
                L(
                    "Words that must all be in the title, any order; * any text, ? one character; | between alternatives.",
                    "Слова, которые все должны быть в названии, в любом порядке; * — любой текст, ? — один символ; | — «или».",
                ),
                p,
            ),
        });
        ed = ed.child(ed_field(
            L("Must not contain", "Не должно содержать"),
            text_box(&i.not, f_not, not_err.is_some(), true, p),
            p,
        ));
        ed = ed.child(match &not_err {
            Some(e) => field_err(e.clone(), p).mt(px(4.)),
            None => small_hint(
                L(
                    "Skips an item that matches, written the same way: 720p|cam skips either.",
                    "Отсеивает подходящую запись; пишется так же: 720p|cam отсеет любое из двух.",
                ),
                p,
            ),
        });
        let use_regex = rule.use_regex;
        ed = ed.child(
            div().mt(px(10.)).flex().child(
                check(
                    "rr-regex",
                    use_regex,
                    false,
                    L("Use regular expressions", "Регулярные выражения"),
                    p,
                )
                .text_size(theme::fs(13.))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_rule(cx, |r| {
                        r.use_regex = !use_regex;
                        true
                    })
                })),
            ),
        );

        // Episodes: the filter, the smart filter, ignoring for N days
        ed = ed.child(ed_field(
            L("Episode filter", "Фильтр эпизодов"),
            text_box(&i.episodes, f_ep, ep_err.is_some(), true, p),
            p,
        ));
        ed = ed.child(match &ep_err {
            Some(e) => field_err(e.clone(), p).mt(px(4.)),
            None => small_hint(
                L(
                    "1x2;8-15;5;30-; takes season 1, episodes 2, 5, 8 to 15, and from 30 on with every later season. Empty: no filter.",
                    "1x2;8-15;5;30-; — первый сезон, эпизоды 2, 5, с 8 по 15 и с 30-го дальше вместе со всеми следующими сезонами. Пусто — без фильтра.",
                ),
                p,
            ),
        });
        let smart = rule.smart_filter;
        let taken = rule.previously_matched.len();
        // The button goes under the tick in a narrow editor, instead of squeezing its words
        // into «эпизод / ов».
        ed = ed.child(
            div()
                .mt(px(10.))
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x(px(12.))
                .gap_y(px(6.))
                .child(
                    check(
                        "rr-smart",
                        smart,
                        false,
                        L("Use smart episode filter", "Умный фильтр эпизодов"),
                        p,
                    )
                    .flex_shrink_0()
                    .text_size(theme::fs(13.))
                    .tooltip(tip(L(
                        "Takes each episode once (S01E02, 1x02, a date), whichever feed or quality it comes in; a REPACK or PROPER too, as Settings \u{2192} RSS say.",
                        "Берёт каждый эпизод один раз (S01E02, 1x02, дата), из какой бы ленты и в каком бы качестве он ни пришёл; REPACK и PROPER — как указано в настройках RSS.",
                    )))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit_rule(cx, |r| {
                            r.smart_filter = !smart;
                            true
                        })
                    })),
                )
                .child(div().flex_1())
                .child(
                    btn(
                        "rr-clear-eps",
                        Btn::Quiet,
                        Size::Sm,
                        None,
                        l2(
                            format!("Clear downloaded episodes ({taken})"),
                            format!("Забыть скачанные эпизоды ({taken})"),
                        ),
                        taken == 0 && rule.last_match.is_none(),
                        p,
                    )
                    .tooltip(tip(L(
                        "The smart filter and \u{201c}ignore for N days\u{201d} start over; takes effect when the rules are saved.",
                        "Умный фильтр и «не брать N дней» начнут заново; применится, когда правила будут сохранены.",
                    )))
                    .when(taken > 0 || rule.last_match.is_some(), |b| {
                        b.on_click(cx.listener(|this, _, _, cx| this.clear_episodes(cx)))
                    }),
                ),
        );
        let last = match rule.last_match {
            Some(t) => l2(
                format!("Last match: {}", ago(t, unix_now())),
                format!("Последнее совпадение: {}", ago(t, unix_now())),
            ),
            None => L("Last match: unknown", "Последнее совпадение: неизвестно").to_owned(),
        };
        ed = ed.child(
            div()
                .flex()
                .flex_wrap()
                .items_end()
                .gap_x(px(12.))
                .child(ed_field(
                    L(
                        "Ignore subsequent matches for (days)",
                        "Не брать новые совпадения (дней)",
                    ),
                    div()
                        .w(px(120.))
                        .child(text_box(&i.days, f_days, false, true, p)),
                    p,
                ))
                .child(
                    div()
                        .pb(px(8.))
                        .text_size(theme::fs(12.))
                        .text_color(p.text_3)
                        .child(last),
                ),
        );
        ed = ed.child(small_hint(
            L(
                "After a match the rule waits this long before it takes another. 0: never waits.",
                "После совпадения правило ждёт столько дней, прежде чем взять следующее. 0 — не ждёт.",
            ),
            p,
        ));

        // Category and folder
        let mut choices = vec![L("none", "без категории").to_owned()];
        choices.extend(cats.iter().map(|c| c.name.clone()));
        if let Some(u) = &unknown_cat {
            choices.push(u.clone());
        }
        let chosen = match &rule.category {
            None => 0,
            Some(c) => choices
                .iter()
                .skip(1)
                .position(|x| x == c)
                .map_or(0, |n| n + 1),
        };
        let picks = choices.clone();
        let cat_select = select(
            "rr-cat",
            &choices,
            chosen,
            32.,
            p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            Rc::new(move |this: &mut Self, n, _, cx| {
                let next = (n > 0).then(|| picks[n].clone());
                this.edit_rule(cx, move |r| {
                    let changed = r.category != next;
                    r.category = next;
                    changed
                });
            }),
            self.menus.open == Some("rr-cat"),
        );
        // Where it goes, and over it, small, whose folder that is: the path has a line of its
        // own instead of being cut after "the category's folder, D:\Downlo…".
        let (whose, folder_text) = match (&rule.folder, &cat) {
            (Some(f), _) => (None, f.clone()),
            (
                None,
                Some(Category {
                    folder: Some(f), ..
                }),
            ) => (
                Some(L("the category's folder", "папка категории")),
                f.clone(),
            ),
            _ => (None, L("the download folder", "папка загрузок").to_owned()),
        };
        let mut folder_row = div()
            .min_h(px(32.))
            .flex()
            .items_center()
            .gap(px(8.))
            .child(
                div()
                    .id("rr-folder-t")
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .flex_col()
                    .tooltip(tip(folder_text.clone()))
                    .when_some(whose, |d, w| {
                        d.child(
                            div()
                                .truncate()
                                .text_size(theme::fs(11.5))
                                .line_height(theme::fs(14.))
                                .text_color(p.text_3)
                                .child(w),
                        )
                    })
                    .child(
                        div()
                            .truncate()
                            .text_size(theme::fs(13.))
                            .line_height(theme::fs(18.))
                            .text_color(p.text)
                            .child(folder_text),
                    ),
            )
            .child(
                btn(
                    "rr-folder",
                    Btn::Ghost,
                    Size::Sm,
                    Some(glyph::FOLDER),
                    L("Choose\u{2026}", "Выбрать\u{2026}"),
                    false,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| this.pick_folder(cx))),
            );
        if rule.folder.is_some() {
            folder_row = folder_row.child(
                ibtn(
                    "rr-folder-x",
                    glyph::CANCEL,
                    30.,
                    L("Use the usual folder", "Обычная папка"),
                    false,
                    p,
                )
                .on_click(cx.listener(|this, _, _, cx| {
                    this.edit_rule(cx, |r| {
                        r.folder = None;
                        true
                    })
                })),
            );
        }
        // Side by side when there is room; in a narrow editor the folder goes under the
        // category, so its path and button are not squeezed to a few letters.
        ed = ed.child(
            div()
                .flex()
                .flex_wrap()
                .gap_x(px(12.))
                .child(ed_field(L("Category", "Категория"), cat_select, p))
                .child(
                    ed_field(L("Save to", "Куда сохранять"), folder_row, p)
                        .flex_1()
                        .min_w(px(250.)),
                ),
        );
        if cats.is_empty() {
            ed = ed.child(small_hint(
                L(
                    "Categories are made in Settings \u{2192} Downloads.",
                    "Категории создаются в настройках, раздел «Загрузки».",
                ),
                p,
            ));
        }
        // Tags and the content layout
        let layouts = [
            (None, L("As in Settings", "Как в настройках")),
            (
                Some(ContentLayout::Original),
                L("Original", "Как в торренте"),
            ),
            (
                Some(ContentLayout::Subfolder),
                L("Create subfolder", "Создать подпапку"),
            ),
            (
                Some(ContentLayout::NoSubfolder),
                L("Don't create", "Без подпапки"),
            ),
        ];
        let layout_names: Vec<String> = layouts.iter().map(|(_, n)| (*n).to_owned()).collect();
        let layout_now = layouts
            .iter()
            .position(|(l, _)| *l == rule.content_layout)
            .unwrap_or(0);
        let layout_select = select(
            "rr-layout",
            &layout_names,
            layout_now,
            32.,
            p,
            window,
            cx,
            |this: &mut Self| &mut this.menus,
            Rc::new(move |this: &mut Self, n, _, cx| {
                let next = layouts[n].0;
                this.edit_rule(cx, move |r| {
                    let changed = r.content_layout != next;
                    r.content_layout = next;
                    changed
                });
            }),
            self.menus.open == Some("rr-layout"),
        );
        // The layout goes under the tags where their box would have no room (a Mac's small window).
        ed = ed.child(
            div()
                .flex()
                .flex_wrap()
                .gap_x(px(12.))
                .child(
                    ed_field(
                        L("Tags", "Метки"),
                        text_box(&i.tags, f_tags, false, false, p),
                        p,
                    )
                    .flex_1()
                    .min_w(px(160.)),
                )
                .child(ed_field(
                    L("Content layout", "Раскладка файлов"),
                    layout_select,
                    p,
                )),
        );
        ed = ed.child(small_hint(
            L(
                "Tags separated by commas go to every download the rule adds.",
                "Метки через запятую получит каждая загрузка, добавленная правилом.",
            ),
            p,
        ));
        let paused = rule.paused;
        ed = ed.child(
            div().mt(px(10.)).flex().child(
                check(
                    "rr-paused",
                    paused,
                    false,
                    L(
                        "Add paused, don't start",
                        "Добавлять на паузе, не запускать",
                    ),
                    p,
                )
                .text_size(theme::fs(13.))
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.edit_rule(cx, |r| {
                        r.paused = !paused;
                        true
                    })
                })),
            ),
        );

        // Test and delete
        let test_off = self.testing || must_err.is_some() || not_err.is_some() || ep_err.is_some();
        let tested = rule.clone();
        // Test on the left, the copy and the delete on the right; in a narrow editor (960 px,
        // Russian) the right pair wraps under it instead of running out of the column.
        ed = ed.child(
            div()
                .mt(px(16.))
                .flex()
                .flex_wrap()
                .items_center()
                .justify_between()
                .gap_x(px(10.))
                .gap_y(px(8.))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .gap(px(10.))
                        .child(
                            btn(
                                "rr-test",
                                Btn::Ghost,
                                Size::Md,
                                Some(glyph::FILTER),
                                L("Test", "Проверить"),
                                test_off,
                                p,
                            )
                            .when(!test_off, |b| {
                                b.on_click(cx.listener(move |this, _, _, cx| {
                                    this.run_test(tested.clone(), cx)
                                }))
                            }),
                        )
                        .when(self.testing, |d| d.child(spinner("rr-testing", 16., p))),
                )
                .child(
                    div()
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap_x(px(10.))
                        .gap_y(px(8.))
                        .child(
                            btn(
                                "rr-clone",
                                Btn::Quiet,
                                Size::Md,
                                Some(glyph::COPY),
                                L("Clone rule", "Копия правила"),
                                false,
                                p,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.clone_current(cx))),
                        )
                        .child(
                            btn(
                                "rr-delete",
                                Btn::Quiet,
                                Size::Md,
                                Some(glyph::DELETE),
                                L("Delete rule", "Удалить правило"),
                                false,
                                p,
                            )
                            .on_click(cx.listener(|this, _, _, cx| this.delete_rule(cx))),
                        ),
                ),
        );

        // `.rr-test`: what the rule takes right now
        if let Some((tested, ids)) = &self.test
            && *tested == rule
        {
            let matched: Vec<&RssItem> =
                self.items.iter().filter(|x| ids.contains(&x.id)).collect();
            let mut box_ = div()
                .mt(px(12.))
                .px(px(12.))
                .py(px(10.))
                .rounded(theme::r(8.))
                .bg(p.k.opacity(0.10))
                .text_size(theme::fs(13.))
                .line_height(theme::fs(19.))
                .text_color(p.text);
            if matched.is_empty() {
                box_ = box_.child(L(
                    "No items match right now. Loosen the words or choose more feeds.",
                    "Сейчас ничего не подходит. Ослабьте условия или выберите больше лент.",
                ));
            } else {
                let n = count(
                    matched.len() as u64,
                    ["item matches", "items match"],
                    ["запись подходит", "записи подходят", "записей подходит"],
                );
                let mut ul = div().mt(px(6.)).mb(px(2.)).flex().flex_col();
                for x in matched.iter().take(6) {
                    ul = ul.child(
                        div()
                            .flex()
                            .gap(px(8.))
                            .pl(px(6.))
                            .child(div().flex_shrink_0().child("\u{2022}"))
                            // A long title wraps inside the box; «already downloaded» follows it,
                            // or goes under it when the line is full.
                            .child(
                                div()
                                    .flex_1()
                                    .min_w_0()
                                    .flex()
                                    .flex_wrap()
                                    .child(div().min_w_0().child(x.title.clone()))
                                    .when(x.downloaded, |d| {
                                        d.child(div().text_color(p.text_3).child(L(
                                            "\u{a0}\u{b7} already downloaded",
                                            "\u{a0}\u{b7} уже скачано",
                                        )))
                                    }),
                            ),
                    );
                }
                box_ = box_
                    .child(
                        div()
                            .font_weight(FontWeight::SEMIBOLD)
                            .child(l2(format!("{n} right now:"), format!("Сейчас {n}:"))),
                    )
                    .child(ul);
                if matched.len() > 6 {
                    let more = matched.len() - 6;
                    box_ = box_.child(
                        div()
                            .text_color(p.text_3)
                            .child(l2(format!("and {more} more"), format!("и ещё {more}"))),
                    );
                }
            }
            ed = ed.child(box_);
        }
        div()
            .relative()
            .flex_1()
            .min_w_0()
            .min_h_0()
            .flex()
            .flex_col()
            .child(ed)
            .children(scroll_thumb(&self.ed_scroll, p.line_2))
            .into_any_element()
    }
}
