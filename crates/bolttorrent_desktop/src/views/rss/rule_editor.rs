//! The page of a rule: on the left what it takes, from where and where to, the rare things last;
//! on the right what fits of the items there are (`matches`). Its button keeps the rule.

use crate::views::after::After as _;
use crate::theme::Words as _;
use std::rc::Rc;

use bolttorrent_services::NO_FEEDS;
use gpui_kit::{
    AnyElement, AsyncApp, Context, Div, Entity, Focusable as _, FontWeight,
    InteractiveElement as _, IntoElement as _, ParentElement as _, PathPromptOptions, SharedString,
    StatefulInteractiveElement as _, Styled as _, WeakEntity, Window, div,
    prelude::FluentBuilder as _, px,
};
use gpui_kit::component::input::InputState;

use super::{
    Inputs, RssView, ed_field, episode_error, expr_error, feeds_note, ibtn,
    rules::{Series, starts_at},
    seg_btn, text_box, text_scale, unix_now,
};
use crate::{
    api::{Category, ContentLayout, RssRule},
    format::ago,
    i18n::{L, Lf},
    theme::{self, KeyStop as _, Palette, glyph},
    views::dialogs::{
        Btn, Size, btn, check, field_err,
        gate::folder::{self, Tone},
        hint, scroll_thumb, select, tip,
    },
};

impl RssView {
    /// The page of the draft, both columns.
    pub(super) fn rule_page(&mut self, inner: f32, window: &mut Window, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let like = self.draft.as_ref().is_some_and(|d| d.like.is_some());
        let form = if like { self.like_form(window, p, cx) } else { self.boxes(window, p, cx) };
        let left = (inner * 0.54).round();
        div()
            .flex_1()
            .min_h_0()
            .col()
            .children(self.stopped_note(p, cx))
            .child(
                div()
                    .flex_1()
                    .min_h_0()
                    .flex()
                    .gap(px(20.))
                    .child(
                        div()
                            .relative()
                            .w(px(left))
                            .flex_shrink_0()
                            .min_h_0()
                            .col()
                            .child(
                                div()
                                    .id("rr-ed")
                                    .track_scroll(&self.ed_scroll)
                                    .key_scroll(&self.ed_scroll)
                                    .flex_1()
                                    .min_h_0()
                                    .overflow_y_scroll()
                                    .pr(px(8.))
                                    .pb(px(12.))
                                    .col()
                                    .child(div().flex_shrink_0().child(form)),
                            )
                            .children(scroll_thumb(&self.ed_scroll, p.line_2)),
                    )
                    .child(self.matches_pane(p, cx)),
            )
            .into_any_element()
    }

    /// Over the page: the way back and what this is.
    pub(super) fn page_head(&self, p: &Palette, cx: &mut Context<Self>) -> Div {
        let Some(d) = &self.draft else {
            return div();
        };
        let title = match (&d.like, &d.base) {
            (Some(l), _) => super::more_like::next_words(l.release.is_series()).to_owned(),
            (None, Some(b)) => b.name.clone(),
            (None, None) => L("New rule", "Новое правило").to_owned(),
        };
        let back = match self.tab {
            _ if self.from_search => L("Search", "Поиск"),
            super::Tab::Items => L("Items", "Записи"),
            super::Tab::Rules => L("Rules", "Правила"),
        };
        div()
            .flex_shrink_0()
            .h(px(40.))
            .row(10.)
            .child(
                btn("rr-back", Btn::Quiet, Size::Sm, Some(glyph::BACK), back, false, p)
                    // Its arrow stands under the window's title.
                    .ml(px(-8.))
                    .on_click(cx.listener(|this, _, _, cx| this.leave_draft(cx))),
            )
            .child(div().w(px(1.)).h(px(16.)).bg(p.line_2))
            .child(
                div()
                    .rest()
                    .truncate()
                    .text_size(theme::fs(14.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(title),
            )
    }

    pub(super) fn page_footer(&self, p: &Palette, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let changed = self.draft.as_ref().is_some_and(|d| d.changed());
        // As it is kept already: there is nothing to keep.
        let off = self.draft.as_ref().is_some_and(|d| !changed && d.base.is_some() || d.unread() || d.busy);
        vec![
            div().flex_1().into_any_element(),
            btn("rr-cancel", Btn::Ghost, Size::Md, None, L("Cancel", "Отмена"), false, p)
                .on_click(cx.listener(|this, _, _, cx| this.leave_draft(cx)))
                .into_any_element(),
            btn("rr-save", Btn::Primary, Size::Md, None, self.save_words(cx), off, p)
                .debug_selector(|| "rr-save".into())
                .when(!off, |b| b.on_click(cx.listener(|this, _, _, cx| this.save_draft(cx))))
                .into_any_element(),
        ]
    }

    fn set_series(&mut self, to: Series, cx: &mut Context<Self>) {
        let Some(d) = self.draft.as_mut() else { return };
        if d.series == to {
            return;
        }
        d.series = to;
        let filter = match to {
            Series::All => String::new(),
            Series::From => {
                let (s, e) = starts_at(&d.rule.episode_filter).unwrap_or((1, 1));
                format!("{s}x{e}-;")
            }
            Series::Own => d.rule.episode_filter.clone(),
        };
        self.edit_rule(cx, |r| {
            r.episode_filter = filter;
            // Whoever follows a series wants each episode once.
            r.smart_filter |= to == Series::From;
            true
        });
        // The boxes show what the choice made of the filter.
        self.page += 1;
        cx.notify();
    }

    /// The season or the first episode was typed.
    pub(super) fn start_typed(&mut self, cx: &mut Context<Self>) {
        let of = |s: &Entity<InputState>| s.read(cx).value().trim().parse::<u32>().ok();
        let Some((s, e)) = self.inputs.as_ref().map(|i| (of(&i.season), of(&i.first))) else {
            return;
        };
        if self.draft.as_ref().is_none_or(|d| d.series != Series::From) {
            return;
        }
        let next = format!("{}x{}-;", s.unwrap_or(1), e.unwrap_or(0));
        self.edit_rule(cx, |r| {
            let changed = r.episode_filter != next;
            r.episode_filter = next;
            changed
        });
    }

    /// The boxes of a rule.
    fn boxes(&mut self, window: &mut Window, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let (Some(d), Some(i)) = (&self.draft, &self.inputs) else {
            return div().into_any_element();
        };
        let (rule, err, series) = (d.rule.clone(), d.err.clone(), d.series);
        let focused = |s: &Entity<InputState>, cx: &Context<Self>| s.focus_handle(cx).contains_focused(window, cx);
        let must_err = err.must.or_else(|| expr_error(&rule.must_contain, rule.use_regex));
        let not_err = err.not.or_else(|| expr_error(&rule.must_not_contain, rule.use_regex));
        let ep_err = err.episodes.or_else(|| episode_error(&rule.episode_filter));
        let boxed = |s: &Entity<InputState>, bad: bool, mono: bool, cx: &Context<Self>| text_box(s, focused(s, cx), bad, mono, p);
        let small = |t: &str| hint(t.to_owned(), p).mt(px(4.));

        let mut out = div()
            .col()
            .child(ed_field(L("Name", "Название"), boxed(&i.name, err.name.is_some(), false, cx), p).mt_0())
            .when_some(err.name, |d, e| d.child(field_err(e, p).mt(px(4.))));

        out = out.child(ed_field(L("Words in the name", "Слова в названии"), boxed(&i.must, must_err.is_some(), true, cx), p));
        out = out.child(match &must_err {
            Some(e) => field_err(e.clone(), p).mt(px(4.)),
            None if rule.use_regex => small(L("A regular expression, any case.", "Регулярное выражение, регистр не важен.")),
            None if rule.must_contain.trim().is_empty() => small(L(
                "Left empty, it takes every new item of the feeds chosen below.",
                "Если оставить пустым, подойдёт каждая новая запись выбранных ниже лент.",
            )),
            None if bolttorrent_services::rule_has_name(&rule.must_contain) => small(L(
                "In quotation marks is the whole name, the other words stand anywhere. | means \u{201c}or\u{201d}, ? any one character, * any text.",
                "В кавычках название целиком, остальные слова в любом месте. | значит «или», ? любой один знак, * любой текст.",
            )),
            None => small(L(
                "All of them, in any order. | means \u{201c}or\u{201d}, ? any one character, * any text.",
                "Все эти слова в любом порядке. | значит «или», ? любой один знак, * любой текст.",
            )),
        });
        out = out.child(ed_field(L("But without", "Кроме"), boxed(&i.not, not_err.is_some(), true, cx), p));
        out = out.child(match &not_err {
            Some(e) => field_err(e.clone(), p).mt(px(4.)),
            None => small(L("720p|cam leaves out both.", "720p|cam отсеет и то, и другое.")),
        });

        // The episodes.
        let seg = div()
            .flex()
            .gap(px(2.))
            .p(px(3.))
            .rounded(theme::r(8.))
            .bg(p.raise_2)
            .child(
                seg_btn("rr-ep-all", L("All", "Все"), series == Series::All, p)
                    .on_click(cx.listener(|this, _, _, cx| this.set_series(Series::All, cx))),
            )
            .child(
                seg_btn("rr-ep-from", L("Starting from", "Начиная с"), series == Series::From, p)
                    .on_click(cx.listener(|this, _, _, cx| this.set_series(Series::From, cx))),
            )
            .child(
                seg_btn("rr-ep-own", L("Some of them", "Выборочно"), series == Series::Own, p)
                    .on_click(cx.listener(|this, _, _, cx| this.set_series(Series::Own, cx))),
            );
        let word = |t: &str| div().text_size(theme::fs(13.)).text_color(p.text_2).child(t.to_owned());
        let mut eps = div().flex().flex_wrap().items_center().gap(px(10.)).child(seg);
        if series == Series::From {
            let small = |s: &Entity<InputState>, cx: &Context<Self>| div().w(px((56. * text_scale()).round())).child(boxed(s, false, false, cx));
            eps = eps.child(
                div()
                    .debug_selector(|| "rr-from".into())
                    .row(8.)
                    .child(word(L("season", "сезона")))
                    .child(small(&i.season, cx))
                    .child(word(L("episode", "серии")))
                    .child(small(&i.first, cx)),
            );
        }
        out = out.child(ed_field(L("Episodes", "Серии"), eps, p));
        if series == Series::Own {
            out = out.child(div().mt(px(8.)).child(boxed(&i.episodes, ep_err.is_some(), true, cx)));
            out = out.child(match &ep_err {
                Some(e) => field_err(e.clone(), p).mt(px(4.)),
                None => small(L(
                    "1x2;8-15;5;30-; means season 1: episodes 2, 5, 8 to 15, and from 30 on with every later season.",
                    "1x2;8-15;5;30-; значит первый сезон: серии 2, 5, с 8 по 15 и с 30-й дальше вместе со следующими сезонами.",
                )),
            });
        }
        let smart = rule.smart_filter;
        out = out.child(
            div().mt(px(10.)).flex().child(
                check("rr-smart", smart, false, L("Each episode once", "Каждую серию один раз"), p)
                    .text_size(theme::fs(13.))
                    .tooltip(tip(L(
                        "Whichever feed or quality it comes in first. A corrected release (REPACK, PROPER) counts as Settings \u{2192} RSS say.",
                        "Из какой ленты и в каком качестве она пришла раньше, та и скачается. Исправленный релиз (REPACK, PROPER) берётся, как указано в настройках RSS.",
                    )))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit_rule(cx, |r| {
                            r.smart_filter = !smart;
                            true
                        })
                    })),
            ),
        );
        out = out.child(self.feeds_field(&rule, p, cx));
        out = out.child(self.place_fields(window, p, cx));
        out.child(self.rare_fields(&rule, window, p, cx)).into_any_element()
    }

    /// All feeds, or the chosen ones.
    fn feeds_field(&self, rule: &RssRule, p: &Palette, cx: &mut Context<Self>) -> Div {
        let feeds = self.feeds.as_deref().unwrap_or_default();
        let some = !rule.feeds.is_empty();
        let first: Vec<String> = feeds.iter().take(1).map(|f| f.id.clone()).collect();
        let seg = div()
            .flex()
            .gap(px(2.))
            .p(px(3.))
            .rounded(theme::r(8.))
            .bg(p.raise_2)
            .child(seg_btn("rr-seg-all", L("All feeds", "Все ленты"), !some, p).on_click(cx.listener(|this, _, _, cx| {
                this.edit_rule(cx, |r| {
                    let changed = !r.feeds.is_empty();
                    r.feeds.clear();
                    changed
                })
            })))
            .child({
                let b = seg_btn("rr-seg-some", L("Chosen", "Выбранные"), some, p);
                if first.is_empty() && !some {
                    // Nothing to choose from yet: it says so instead of doing nothing.
                    b.opacity(0.45).cursor_default().tooltip(tip(L("Add a feed first", "Сначала добавьте ленту")))
                } else {
                    b.on_click(cx.listener(move |this, _, _, cx| {
                        let first = first.clone();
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
        let mut field = ed_field(L("From", "Откуда"), div().flex().child(seg), p);
        if !some {
            return field;
        }
        if let Some(note) = feeds_note(rule, feeds) {
            field = field.child(div().text_size(theme::fs(12.)).text_color(p.amber).child(note));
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
                check(SharedString::from(format!("rr-feed-{n}")), on, false, f.name.clone(), p)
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
        field.child(boxes)
    }

    /// The category and the folder of what the rule downloads.
    pub(super) fn place_fields(&self, window: &mut Window, p: &Palette, cx: &mut Context<Self>) -> Div {
        let Some(d) = &self.draft else {
            return div();
        };
        let rule = d.rule.clone();
        let cats: Vec<Category> =
            self.model.read(cx).snap.as_deref().map(|s| s.settings.categories.clone()).unwrap_or_default();
        let cat = cats.iter().find(|c| Some(&c.name) == rule.category.as_ref()).cloned();
        let mut choices = vec![L("No category", "Без категории").to_owned()];
        choices.extend(cats.iter().map(|c| c.name.clone()));
        // One that is gone since the rule was written is named all the same.
        choices.extend(rule.category.clone().filter(|_| cat.is_none()));
        let chosen = rule
            .category
            .as_ref()
            .and_then(|c| choices.iter().skip(1).position(|x| x == c))
            .map_or(0, |n| n + 1);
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
        // Where it goes, and whose folder that is.
        let (whose, folder) = match (&rule.folder, &cat) {
            (Some(f), _) => (None, f.clone()),
            (None, Some(Category { folder: Some(f), .. })) => (Some(L("The category's folder", "Папка категории")), f.clone()),
            _ => {
                let usual = self.model.read(cx).app.as_ref().map(|a| a.download_dir.clone()).filter(|d| !d.is_empty());
                (Some(L("The download folder", "Папка загрузок")), usual.unwrap_or_default())
            }
        };
        let own = rule.folder.is_some();
        let (tone, room) = self.room_in(&folder, cx);
        let said = match whose {
            Some(w) if tone != Tone::Bad => format!("{w} · {room}"),
            _ => room,
        };
        let row = div()
            .row(8.)
            .child(
                folder::card("rr-folder", folder, (tone, said), false, p)
                    .rest()
                    .on_click(cx.listener(|this, _, _, cx| this.pick_folder(cx))),
            )
            .when(own, |d| {
                d.child(
                    ibtn("rr-folder-x", glyph::CANCEL, 28., L("Use the usual folder", "Обычная папка"), false, p).on_click(
                        cx.listener(|this, _, _, cx| {
                            this.edit_rule(cx, |r| {
                                r.folder = None;
                                true
                            })
                        }),
                    ),
                )
            });
        div()
            .child(ed_field(L("Category", "Категория"), div().flex().child(cat_select), p))
            .child(ed_field(L("Save to", "Куда сохранять"), row, p))
    }

    /// What the disk says of the folder a rule saves to, asked once for each folder of a page.
    fn room_in(&self, folder: &str, cx: &mut Context<Self>) -> (Tone, String) {
        let known = {
            let d = self.disk.borrow();
            (d.0 == self.page && d.1 == folder).then_some(d.2)
        };
        let Some(look) = known else {
            let of = (self.page, folder.to_owned());
            self.disk.replace((of.0, of.1.clone(), None));
            if !folder.is_empty() {
                let call = self.model.read(cx).backend().look_at_dir(folder, false);
                cx.after_ok(call, move |this, look, cx| {
                    let mut d = this.disk.borrow_mut();
                    if (d.0, &d.1) == (of.0, &of.1) {
                        d.2 = Some(look);
                        cx.notify();
                    }
                });
            }
            // Held for the answer, which mostly comes at once.
            return (Tone::Calm, "\u{a0}".to_owned());
        };
        look.map_or((Tone::Calm, "\u{a0}".to_owned()), |l| folder::says(&l, folder, None, None))
    }

    /// What few rules need, last.
    fn rare_fields(&self, rule: &RssRule, window: &mut Window, p: &Palette, cx: &mut Context<Self>) -> Div {
        let Some(i) = &self.inputs else {
            return div();
        };
        let Inputs { days, tags, .. } = i;
        let focused = |s: &Entity<InputState>, cx: &Context<Self>| s.focus_handle(cx).contains_focused(window, cx);
        let (f_days, f_tags) = (focused(days, cx), focused(tags, cx));
        let small = |t: &str| hint(t.to_owned(), p).mt(px(4.));
        let layouts = [
            (None, L("As in Settings", "Как в настройках")),
            (Some(ContentLayout::Original), L("Original", "Как в торренте")),
            (Some(ContentLayout::Subfolder), L("Create subfolder", "Создать подпапку")),
            (Some(ContentLayout::NoSubfolder), L("Don't create", "Без подпапки")),
        ];
        let names: Vec<String> = layouts.iter().map(|(_, n)| (*n).to_owned()).collect();
        let now = layouts.iter().position(|(l, _)| *l == rule.content_layout).unwrap_or(0);
        let layout = select(
            "rr-layout",
            &names,
            now,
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
        let (paused, regex) = (rule.paused, rule.use_regex);
        let taken = rule.previously_matched.len();
        let remembers = taken > 0 || rule.last_match.is_some();
        div()
            .mt(px(18.))
            .pt(px(14.))
            .border_t_1()
            .border_color(p.line)
            .child(
                div()
                    .text_size(theme::fs(13.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(L("Rarely needed", "Редкое")),
            )
            .child(
                div()
                    .flex()
                    .flex_wrap()
                    .gap_x(px(16.))
                    .child(
                        ed_field(L("Tags, with commas", "Метки через запятую"), text_box(tags, f_tags, false, false, p), p)
                            .flex_1()
                            .min_w(px(160.)),
                    )
                    .child(ed_field(L("Layout", "Раскладка"), div().flex().child(layout), p)),
            )
            .child(ed_field(
                L("Days to wait after a download", "Сколько дней ждать после загрузки"),
                div().w(px((90. * text_scale()).round())).child(text_box(days, f_days, false, false, p)),
                p,
            ))
            .child(small(L(
                "The rule takes nothing for so long after it took one. 0: it doesn't wait.",
                "Столько дней после очередной загрузки правило ничего не берёт. 0: не ждёт.",
            )))
            .child(
                div().mt(px(10.)).flex().child(
                    check("rr-paused", paused, false, L("Add paused, don't start", "Добавлять на паузе, не запускать"), p)
                        .text_size(theme::fs(13.))
                        .on_click(cx.listener(move |this, _, _, cx| {
                            this.edit_rule(cx, |r| {
                                r.paused = !paused;
                                true
                            })
                        })),
                ),
            )
            .child(
                div().mt(px(8.)).flex().child(
                    check(
                        "rr-regex",
                        regex,
                        false,
                        L("The words are regular expressions", "Слова заданы регулярными выражениями"),
                        p,
                    )
                    .text_size(theme::fs(13.))
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.edit_rule(cx, |r| {
                            r.use_regex = !regex;
                            true
                        })
                    })),
                ),
            )
            .when(remembers, |d| {
                let last = rule.last_match.map(|t| ago(t, unix_now()));
                let said = match (&last, taken) {
                    (Some(t), 0) => Lf!("It took one {t}.", "Последний раз взяло {t}."),
                    (Some(t), n) => Lf!(
                        "It remembers {n} episodes, the last from {t}.",
                        "Помнит серий: {n}, последняя {t}.",
                    ),
                    (None, n) => Lf!("It remembers {n} episodes.", "Помнит серий: {n}."),
                };
                d.child(
                    div()
                        .mt(px(12.))
                        .flex()
                        .flex_wrap()
                        .items_center()
                        .gap(px(8.))
                        .child(div().text_size(theme::fs(12.)).text_color(p.text_2).child(said))
                        .child(
                            btn("rr-clear-eps", Btn::Quiet, Size::Sm, None, L("Forget them", "Забыть"), false, p)
                                .tooltip(tip(L(
                                    "Episodes it took before may be downloaded again",
                                    "Серии, которые оно уже брало, могут скачаться снова",
                                )))
                                .on_click(cx.listener(|this, _, _, cx| {
                                    this.edit_rule(cx, |r| {
                                        r.previously_matched.clear();
                                        r.last_match = None;
                                        r.take_state = true;
                                        true
                                    })
                                })),
                        ),
                )
            })
    }

    fn pick_folder(&mut self, cx: &mut Context<Self>) {
        let rx = cx.prompt_for_paths(PathPromptOptions {
            files: false,
            directories: true,
            multiple: false,
            prompt: None,
        });
        let model = self.model.clone();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| match rx.await {
            Ok(Ok(Some(paths))) => {
                if let Some(path) = paths.into_iter().next() {
                    let path = path.to_string_lossy().into_owned();
                    let _ = this.update(cx, |this, cx| {
                        this.edit_rule(cx, move |r| {
                            r.folder = Some(path);
                            true
                        })
                    });
                }
            }
            Ok(Err(e)) => {
                model.update(cx, |m, cx| {
                    let what = L("Couldn't open the folder picker", "Не удалось открыть выбор папки");
                    m.failed(what, &e, cx)
                });
            }
            _ => {}
        })
        .detach();
    }
}
