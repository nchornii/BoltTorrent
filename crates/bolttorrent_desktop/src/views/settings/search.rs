//! «Поиск» (Search): the page (`search_page`: the plugins and the search tabs from
//! `search_plugins.rs`, then the Torznab indexers) and the indexers (Jackett, Prowlarr), edited
//! here and saved together by their button; API keys are hidden until shown.

use crate::theme::{KeyStop as _, Words as _};
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::{
    AppContext as _, AsyncWindowContext, Context, Div, Entity, Focusable as _,
    InteractiveElement as _, ParentElement as _, SharedString, StatefulInteractiveElement as _,
    Styled as _, WeakEntity, Window, div, px,
};

use super::{IdxRow, Load, SettingsView, help::Term, is_http_url, ui};
use crate::{
    api::Indexer,
    i18n::{L, Lf},
    model::ToastTone,
    theme::{Palette, glyph},
    views::dialogs::{Btn, Size, btn, spinner},
};

const URL_PLACEHOLDER: &str = "http://127.0.0.1:9117/api/v2.0/indexers/all/results/torznab";

impl SettingsView {
    pub(super) fn load_indexers(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.idx = Some(Load::Loading);
        self.idx_reveal.clear();
        self.idx_errors.clear();
        self.idx_busy = false;
        let gen_ = self.load_gen;
        let task = self.model.update(cx, |m, cx| {
            let call = m.backend().indexers();
            m.act(
                L(
                    "Couldn't read the addresses",
                    "Не удалось прочитать адреса",
                ),
                call,
                cx,
            )
        });
        cx.spawn_in(
            window,
            async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
                let got = task.await;
                let _ = this.update_in(cx, |this, window, cx| {
                    if this.load_gen != gen_ {
                        return;
                    }
                    // Without the saved list an empty editor could overwrite it: offer a retry.
                    match got {
                        Some(list) => {
                            this.idx_subs.clear();
                            let rows = list.iter().map(|x| this.idx_row(x, window, cx)).collect();
                            this.idx_saved = list;
                            this.idx = Some(Load::Ready(rows));
                        }
                        None => this.idx = Some(Load::Failed),
                    }
                    cx.notify();
                });
            },
        )
        .detach();
    }

    /// The boxes of one indexer, filled from it.
    fn idx_row(&mut self, x: &Indexer, window: &mut Window, cx: &mut Context<Self>) -> IdxRow {
        let mut make = |value: &str, placeholder: &str, masked: bool, cx: &mut Context<Self>| {
            let v = value.to_owned();
            let ph = placeholder.to_owned();
            let s: Entity<InputState> = cx.new(|cx| {
                InputState::new(window, cx)
                    .masked(masked)
                    .placeholder(ph)
                    .default_value(v)
            });
            self.idx_subs.push(cx.subscribe_in(
                &s,
                window,
                |this, s, ev: &InputEvent, window, cx| match ev {
                    // A box's error goes as soon as it is typed in (it is checked again on
                    // saving); Enter saves the list, as the button does.
                    InputEvent::Change => {
                        this.idx_typed(s);
                        cx.notify();
                    }
                    InputEvent::PressEnter { .. }
                        if !this.idx_busy && this.idx_values(cx) != this.idx_saved =>
                    {
                        this.idx_submit(window, cx);
                    }
                    _ => {}
                },
            ));
            s
        };
        IdxRow {
            enabled: x.enabled,
            name: make(&x.name, "Jackett", false, cx),
            url: make(&x.url, URL_PLACEHOLDER, false, cx),
            key: make(
                &x.api_key,
                L("if it asks for one", "если он нужен"),
                true,
                cx,
            ),
        }
    }

    /// The list as typed now.
    fn idx_values(&self, cx: &Context<Self>) -> Vec<Indexer> {
        match &self.idx {
            Some(Load::Ready(rows)) => rows
                .iter()
                .map(|r| Indexer {
                    name: r.name.read(cx).value().to_string(),
                    url: r.url.read(cx).value().to_string(),
                    api_key: r.key.read(cx).value().to_string(),
                    enabled: r.enabled,
                })
                .collect(),
            _ => Vec::new(),
        }
    }

    fn idx_add(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let blank = Indexer {
            name: String::new(),
            url: String::new(),
            api_key: String::new(),
            enabled: true,
        };
        let row = self.idx_row(&blank, window, cx);
        let name = row.name.clone();
        if let Some(Load::Ready(rows)) = &mut self.idx {
            rows.push(row);
        }
        name.update(cx, |s, cx| s.focus(window, cx));
        cx.notify();
    }

    /// The box `s` was typed in: its error goes.
    fn idx_typed(&mut self, s: &Entity<InputState>) {
        if let Some(Load::Ready(rows)) = &self.idx
            && let Some((i, r)) = rows
                .iter()
                .enumerate()
                .find(|(_, r)| r.name == *s || r.url == *s)
        {
            self.idx_errors.remove(&(i, r.url == *s));
        }
    }

    fn idx_remove(&mut self, i: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(Load::Ready(rows)) = &mut self.idx
            && i < rows.len()
        {
            rows.remove(i);
            // The lines below move up: every key is hidden again, as its button now says.
            for r in rows.iter() {
                r.key.update(cx, |s, cx| s.set_masked(true, window, cx));
            }
        }
        self.idx_reveal.clear();
        self.idx_errors.clear();
        cx.notify();
    }

    /// Checks every indexer, then saves the list; the first box with a problem gets the focus.
    fn idx_submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let list = self.idx_values(cx);
        let mut errors = std::collections::HashMap::new();
        let mut names = std::collections::HashSet::new();
        let mut first: Option<(usize, bool)> = None;
        for (i, x) in list.iter().enumerate() {
            let n = x.name.trim().to_lowercase();
            if n.is_empty() {
                errors.insert(
                    (i, false),
                    L(
                        "Name it, for example Jackett.",
                        "Дайте название, например Jackett.",
                    )
                    .to_owned(),
                );
            } else if names.contains(&n) {
                errors.insert(
                    (i, false),
                    L("There is one of this name already.", "Такое название уже есть.").to_owned(),
                );
            }
            names.insert(n);
            if errors.contains_key(&(i, false)) && first.is_none() {
                first = Some((i, false));
            }
            if !is_http_url(x.url.trim()) {
                errors.insert(
                    (i, true),
                    L(
                        "Paste the Torznab address: it starts with http:// or https://.",
                        "Вставьте адрес Torznab: он начинается с http:// или https://.",
                    )
                    .to_owned(),
                );
                if first.is_none() {
                    first = Some((i, true));
                }
            }
        }
        self.idx_errors = errors;
        if let Some((i, url)) = first {
            if let Some(Load::Ready(rows)) = &self.idx
                && let Some(r) = rows.get(i)
            {
                let s = if url { r.url.clone() } else { r.name.clone() };
                s.update(cx, |s, cx| s.focus(window, cx));
            }
            cx.notify();
            return;
        }
        let next: Vec<Indexer> = list
            .into_iter()
            .map(|x| Indexer {
                name: x.name.trim().to_owned(),
                url: x.url.trim().to_owned(),
                api_key: x.api_key.trim().to_owned(),
                enabled: x.enabled,
            })
            .collect();
        self.idx_busy = true;
        cx.notify();
        let send = next.clone();
        let task = self.model.update(cx, |m, cx| {
            let call = m.backend().set_indexers(send);
            m.act(
                L(
                    "Couldn't save the addresses",
                    "Не удалось сохранить адреса",
                ),
                call,
                cx,
            )
        });
        cx.spawn_in(
            window,
            async move |this: WeakEntity<Self>, cx: &mut AsyncWindowContext| {
                let ok = task.await.is_some();
                let _ = this.update_in(cx, |this, window, cx| {
                    this.idx_busy = false;
                    if ok {
                        // The trimmed values go back in the boxes.
                        if let Some(Load::Ready(rows)) = &this.idx {
                            for (r, x) in rows.iter().zip(&next) {
                                r.name
                                    .update(cx, |s, cx| s.set_value(x.name.clone(), window, cx));
                                r.url
                                    .update(cx, |s, cx| s.set_value(x.url.clone(), window, cx));
                                r.key
                                    .update(cx, |s, cx| s.set_value(x.api_key.clone(), window, cx));
                            }
                        }
                        this.idx_saved = next;
                        this.model.update(cx, |m, cx| {
                            m.say(L("Addresses saved", "Адреса сохранены"), ToastTone::Ok, cx)
                        });
                    }
                    cx.notify();
                });
            },
        )
        .detach();
    }

    /// «Поиск»: where to search and the plugins' Python, Jackett and Prowlarr, the search tabs.
    pub(super) fn search_page(
        &mut self,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let indexers = ui::Group::new(L("Jackett and Prowlarr", "Jackett и Prowlarr"))
            .icon("radar")
            .about(L(
                "Programs that search many trackers at once, if you have one of them",
                "Программы, которые ищут сразу на многих трекерах, если такая у вас есть",
            ))
            .rows(self.indexer_rows(p, window, cx));
        let body = div().col();
        // The plugins, then the indexers, then what the search tabs remember.
        match self.plugin_groups(p, window, cx) {
            Some((plugins, tabs)) => body
                .child(
                    plugins.icon("puzzle").about(L(
                        "The Internet Archive and the sites you add; a site's plugin needs Python on this computer",
                        "Архив Интернета и сайты, которые вы добавите. Плагину сайта нужен Python на этом компьютере",
                    ))
                    .build(p),
                )
                .child(indexers.build(p))
                .child(
                    tabs.icon("text-search")
                        .about(L(
                            "What the search tabs remember",
                            "Что помнят вкладки поиска",
                        ))
                        .build(p),
                ),
            None => body
                .child(div().mt(px(20.)).child(ui::cs(L("Loading…", "Загрузка…"), false, p)))
                .child(indexers.build(p)),
        }
    }

    /// The rows of «Jackett и Prowlarr»: where the address and key come from, each address,
    /// and the list's buttons (it is saved by its button, not by itself).
    fn indexer_rows(
        &mut self,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<ui::Row> {
        let how = ui::Row::new(
            "set-idx-how",
            L("Where the address and key come from", "Откуда взять адрес и ключ"),
        )
        .hint(L(
            "Copy them from the page of Jackett or Prowlarr. In Jackett it is “Copy Torznab Feed” beside a site, and the API key at the top.",
            "Скопируйте их со страницы Jackett или Prowlarr. В\u{a0}Jackett это кнопка «Copy Torznab Feed» у\u{a0}сайта и API-ключ сверху.",
        ))
        .keywords("jackett prowlarr torznab indexers индексаторы api")
        .help(Term::Torznab)
        .help(Term::Jackett)
        .help(Term::ApiKey);
        let rows_len = match &self.idx {
            Some(Load::Ready(rows)) => rows.len(),
            // Without the saved list an empty editor could overwrite it: offer a retry.
            Some(Load::Failed) => {
                let failed = ui::Row::new(
                    "set-idx-failed",
                    L("Couldn't read the addresses", "Не удалось прочитать адреса"),
                )
                .error(Some(L(
                    "The list waits until it is read, so that it isn't saved over.",
                    "Список ждёт, пока его прочитают, чтобы не сохранить поверх.",
                )))
                .control(
                    ui::button(
                        "set-idx-retry",
                        Some("refresh-cw"),
                        L("Try again", "Повторить"),
                        p,
                    )
                    .on_click(cx.listener(|this, _, window, cx| {
                        this.load_gen += 1;
                        this.load_indexers(window, cx);
                    })),
                );
                return vec![how, failed];
            }
            _ => {
                let wait = ui::Row::new(
                    "set-idx-wait",
                    L("Reading the addresses…", "Читаем адреса…"),
                )
                .control(spinner("set-idx-wait-spin", 16., p));
                return vec![how, wait];
            }
        };
        let values = self.idx_values(cx);
        let dirty = values != self.idx_saved;
        let mut out = vec![how];
        if rows_len == 0 {
            out.push(
                ui::Row::new("set-idx-none", L("No addresses yet", "Адресов пока нет")).hint(
                    L(
                        "Add one to search from BoltTorrent.",
                        "Добавьте, чтобы искать из BoltTorrent",
                    ),
                ),
            );
        }
        for (i, x) in values.iter().enumerate().take(rows_len) {
            out.push(self.idx_card(i, x, p, window, cx));
        }
        let can_save = dirty && !self.idx_busy;
        let mut save = btn(
            "set-idx-save",
            Btn::Primary,
            Size::Sm,
            Some(glyph::SAVE),
            L("Save addresses", "Сохранить адреса"),
            !can_save,
            p,
        );
        if can_save {
            save = save.on_click(cx.listener(|this, _, window, cx| this.idx_submit(window, cx)));
        }
        let add = ui::button(
            "set-idx-add",
            Some("plus"),
            L("Add address", "Добавить адрес"),
            p,
        )
        .on_click(cx.listener(|this, _, window, cx| this.idx_add(window, cx)));
        out.push(
            ui::Row::new("set-idx-save-row", L("Addresses", "Адреса"))
                .hint(L(
                    "Saved only with the button. Leave the page without it, and the changes are lost.",
                    "Сохраняется только кнопкой. Если уйти со страницы без неё, изменения пропадут",
                ))
                .warn(dirty.then_some(L(
                    "Not saved yet. Press «Save addresses» or Enter in a box, or the changes are lost when you leave the page.",
                    "Изменения не\u{a0}сохранены. Нажмите «Сохранить адреса» или Enter в\u{a0}поле, иначе они пропадут, когда вы уйдёте со страницы",
                )))
                .control(
                    div()
                        .row(8.)
                        .child(add)
                        .child(save),
                ),
        );
        out
    }

    /// One indexer as a row: its tick (whether search asks it), its boxes and its bin.
    fn idx_card(
        &mut self,
        i: usize,
        x: &Indexer,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let id = SharedString::from(format!("set-idx-{i}"));
        let Some(Load::Ready(rows)) = &self.idx else {
            return ui::Row::new(id, "");
        };
        let (name_s, url_s, key_s) = (
            rows[i].name.clone(),
            rows[i].url.clone(),
            rows[i].key.clone(),
        );
        let shown = self.idx_reveal.contains(&i);
        let name_err = self.idx_errors.get(&(i, false)).cloned();
        let url_err = self.idx_errors.get(&(i, true)).cloned();
        let text_box = |s: &Entity<InputState>, bad: bool, width: Option<f32>, cx: &Context<Self>| {
            let focus = s.read(cx).focus_handle(cx);
            let focused = focus.is_focused(window);
            ui::text_box(s, focus, focused, bad, width, p)
        };
        let name_box = text_box(&name_s, name_err.is_some(), None, cx);
        let url_box = text_box(&url_s, url_err.is_some(), None, cx);
        let key_box = text_box(&key_s, false, None, cx);
        let label = |t: &str| {
            div()
                .text(12., 16.)
                .text_color(p.text_2)
                .child(t.to_owned())
        };
        let field = |l: &str, control: Div| {
            div()
                .col()
                .gap(px(5.))
                .child(label(l))
                .child(control)
        };
        let remove_label = if x.name.is_empty() {
            L("Remove this address", "Удалить этот адрес").to_owned()
        } else {
            Lf!("Remove {name}", "Удалить {name}", name = x.name)
        };
        let (show_label, show_icon, show_tip) = if shown {
            (L("Hide", "Скрыть"), "eye-off", L("Hide the API key", "Скрыть API-ключ"))
        } else {
            (L("Show", "Показать"), "eye", L("Show the API key", "Показать API-ключ"))
        };
        let tick = div()
            .id(SharedString::from(format!("set-idx-on-{i}")))
            .cursor_pointer()
            .key_stop()
            .child(ui::check_square(x.enabled, p))
            .tooltip(crate::views::dialogs::tip(L(
                "Search here",
                "Искать здесь",
            )))
            .on_click(cx.listener(move |this, _, _, cx| {
                if let Some(Load::Ready(rows)) = &mut this.idx
                    && let Some(r) = rows.get_mut(i)
                {
                    r.enabled = !r.enabled;
                }
                cx.notify();
            }));
        let remove = ui::x_btn(
            SharedString::from(format!("set-idx-del-{i}")),
            "trash",
            remove_label,
            p,
        )
        .on_click(cx.listener(move |this, _, window, cx| this.idx_remove(i, window, cx)));
        let show = ui::button(
            SharedString::from(format!("set-idx-show-{i}")),
            Some(show_icon),
            show_label,
            p,
        )
        .tooltip(crate::views::dialogs::tip(show_tip))
        .on_click(cx.listener(move |this, _, window, cx| {
            let now = this.idx_reveal.contains(&i);
            if now {
                this.idx_reveal.retain(|k| *k != i);
            } else {
                this.idx_reveal.push(i);
            }
            if let Some(Load::Ready(rows)) = &this.idx
                && let Some(r) = rows.get(i)
            {
                r.key.update(cx, |s, cx| s.set_masked(now, window, cx));
            }
            cx.notify();
        }));
        let title = if x.name.trim().is_empty() {
            L("New address", "Новый адрес").to_owned()
        } else {
            x.name.trim().to_owned()
        };
        let error = match (name_err, url_err) {
            (Some(a), Some(b)) => Some(format!("{a} {b}")),
            (a, b) => a.or(b),
        };
        let name_w = px(170. * ui::text_scale());
        ui::Row::new(id, title)
            .lead(tick)
            .hint(if x.enabled {
                L("Search asks it.", "Поиск его опрашивает")
            } else {
                L("Search skips it.", "Поиск его пропускает")
            })
            .error(error)
            .wide()
            .control(
                div()
                    .w_full()
                    .col()
                    .gap(px(10.))
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_end()
                            .gap(px(10.))
                            .child(
                                div()
                                    .flex_shrink_0()
                                    .w(name_w)
                                    .child(field(L("Name", "Название"), name_box)),
                            )
                            .child(
                                div()
                                    .rest()
                                    .child(field(L("Torznab address", "Адрес Torznab"), url_box)),
                            )
                            .child(ui::acts().pb(px(1.)).child(remove)),
                    )
                    .child(
                        div()
                            .w_full()
                            .flex()
                            .items_end()
                            .gap(px(8.))
                            .child(
                                div()
                                    .rest()
                                    .child(field(L("API key", "API-ключ"), key_box)),
                            )
                            .child(show),
                    ),
            )
    }
}