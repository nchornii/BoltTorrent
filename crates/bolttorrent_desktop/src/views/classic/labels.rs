//! Categories and tags where they are seen: filed from the row menu, by dropping rows on the
//! sidebar's lines, and made, renamed and removed in the sidebar itself, without a trip to
//! Settings. The torrents' own speed limits open from the row menu here too.

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, InteractiveElement as _, IntoElement,
    ParentElement as _, Styled as _, Subscription, Window, div, px,
};

use crate::{
    api::{Category, Torrent, TorrentMeta},
    format::speed,
    i18n::{L, Lang, lang},
    model::{AppModel, Lane, ToastAction, ToastTone},
    theme::{self, Palette},
    views::list::{actions as row_actions, sort::cmp_names},
};

use super::{ClassicView, Pop, ui::tok};

/// The limits a torrent's menu offers, KiB/s.
const STEPS: [u32; 6] = [128, 512, 1024, 2048, 5120, 10240];

/// Rows of the table dragged to a category, a tag or a folder: the one under the pointer (with
/// the other picked ones, when it is one of them).
#[derive(Clone)]
pub(super) struct RowsMove(pub String);

/// What is being named in the sidebar.
#[derive(Clone, Debug, PartialEq)]
pub(super) enum NameOf {
    /// A new category, for these torrents at once.
    Category(Vec<String>),
    RenameCategory(String),
    /// A new tag for these torrents: a tag lives on torrents.
    Tag(Vec<String>),
    RenameTag(String),
}

pub(super) struct Naming {
    pub what: NameOf,
    input: Entity<InputState>,
    _sub: Subscription,
}

/// The categories there are: those of Settings, then those only torrents have.
pub(super) fn categories(m: &AppModel) -> Vec<String> {
    let Some(s) = m.snap.as_deref() else {
        return Vec::new();
    };
    let mut cats: Vec<String> = s.settings.categories.iter().map(|c| c.name.clone()).collect();
    for t in &s.torrents {
        if let Some(c) = &t.category
            && !cats.contains(c)
        {
            cats.push(c.clone());
        }
    }
    cats
}

/// The tags the torrents have, by name.
pub(super) fn tags<'a>(list: impl IntoIterator<Item = &'a Torrent>) -> Vec<String> {
    let mut v: Vec<String> = list.into_iter().flat_map(|t| t.tags.iter().cloned()).collect();
    v.sort_by(|a, b| cmp_names(a, b, true).then_with(|| a.cmp(b)));
    v.dedup();
    v
}

/// A torrent's name, category and tags as they are, for a change of one of them.
fn meta(t: &Torrent) -> TorrentMeta {
    TorrentMeta {
        hash: t.info_hash.clone(),
        name: t.display_name.clone(),
        category: t.category.clone(),
        tags: t.tags.clone(),
    }
}

/// The changes that file `list` under `to`; those already there are left alone.
fn filed(list: &[Torrent], to: Option<&str>) -> Vec<TorrentMeta> {
    list.iter()
        .filter(|t| t.category.as_deref() != to)
        .map(|t| TorrentMeta {
            category: to.map(str::to_owned),
            ..meta(t)
        })
        .collect()
}

/// The changes that give `list` the tag, or take it away.
fn tagged(list: &[Torrent], tag: &str, on: bool) -> Vec<TorrentMeta> {
    list.iter()
        .filter(|t| t.tags.iter().any(|x| x == tag) != on)
        .map(|t| {
            let mut m = meta(t);
            m.tags.retain(|x| x != tag);
            if on {
                m.tags.push(tag.to_owned());
            }
            m
        })
        .collect()
}

/// The changes that rename a tag everywhere.
fn retagged(list: &[Torrent], from: &str, to: &str) -> Vec<TorrentMeta> {
    list.iter()
        .filter(|t| t.tags.iter().any(|x| x == from))
        .map(|t| {
            let mut m = meta(t);
            let has = m.tags.iter().any(|x| x == to);
            m.tags.retain(|x| x != from || !has);
            for x in &mut m.tags {
                if x == from {
                    *x = to.to_owned();
                }
            }
            m
        })
        .collect()
}

impl ClassicView {
    fn send_metas(&self, edits: Vec<TorrentMeta>, ok: Option<String>, cx: &mut Context<Self>) {
        if edits.is_empty() {
            return;
        }
        row_actions::batch(
            &self.model,
            L("Couldn't save it", "Не удалось сохранить"),
            |b| b.set_torrents_meta(edits),
            ok,
            cx,
        );
    }

    /// The torrents of these hashes.
    fn torrents_by(&self, hashes: &[String], cx: &Context<Self>) -> Vec<Torrent> {
        let m = self.model.read(cx);
        hashes.iter().filter_map(|h| m.torrent(h).cloned()).collect()
    }

    /// The torrents a drop of `row` carries.
    pub(super) fn dragged(&self, row: &str, cx: &gpui_kit::App) -> Vec<Torrent> {
        row_actions::targets(self.model.read(cx), Some(row))
    }

    pub(super) fn file_under(&self, list: &[Torrent], to: Option<&str>, cx: &mut Context<Self>) {
        self.send_metas(filed(list, to), None, cx);
    }

    pub(super) fn set_tag(&self, list: &[Torrent], tag: &str, on: bool, cx: &mut Context<Self>) {
        self.send_metas(tagged(list, tag, on), None, cx);
    }

    /// «Категория ›» of the row menu.
    pub(super) fn category_pop(&self, list: &[Torrent], cx: &Context<Self>) -> Pop {
        let hashes: Vec<String> = list.iter().map(|t| t.info_hash.clone()).collect();
        let line = |label: String, to: Option<String>| {
            let all = list.iter().all(|t| t.category == to);
            let hashes = hashes.clone();
            Pop::check(label, all, false, move |this, _, cx| {
                let list = this.torrents_by(&hashes, cx);
                this.file_under(&list, to.as_deref(), cx);
            })
        };
        let mut items = vec![line(L("No category", "Без категории").to_owned(), None)];
        items.extend(
            categories(self.model.read(cx))
                .into_iter()
                .map(|c| line(c.clone(), Some(c))),
        );
        items.push(Pop::Sep);
        let for_them = hashes.clone();
        items.push(Pop::item(
            L("New category…", "Новая категория…"),
            Some("plus"),
            move |this, window, cx| this.name(NameOf::Category(for_them.clone()), window, cx),
        ));
        Pop::sub(L("Category", "Категория"), "layout-grid", items)
    }

    /// «Метки ›» of the row menu: each is put on or taken off all the targets.
    pub(super) fn tags_pop(&self, list: &[Torrent], cx: &Context<Self>) -> Pop {
        let hashes: Vec<String> = list.iter().map(|t| t.info_hash.clone()).collect();
        let known = self
            .model
            .read(cx)
            .snap
            .as_deref()
            .map(|s| tags(&s.torrents))
            .unwrap_or_default();
        let mut items: Vec<Pop> = known
            .into_iter()
            .map(|tag| {
                let on = list.iter().all(|t| t.tags.contains(&tag));
                let hashes = hashes.clone();
                Pop::check(tag.clone(), on, false, move |this, _, cx| {
                    let list = this.torrents_by(&hashes, cx);
                    this.set_tag(&list, &tag, !on, cx);
                })
            })
            .collect();
        if !items.is_empty() {
            items.push(Pop::Sep);
        }
        let for_them = hashes.clone();
        items.push(Pop::item(
            L("New tag…", "Новая метка…"),
            Some("plus"),
            move |this, window, cx| this.name(NameOf::Tag(for_them.clone()), window, cx),
        ));
        Pop::sub(L("Tags", "Метки"), "tag", items)
    }

    /// «Пределы скорости ›» of the row menu: the torrents' own.
    pub(super) fn limits_pop(&self, list: &[Torrent]) -> Pop {
        let lines = |up: bool| {
            let of = |t: &Torrent| if up { t.up_limit_kib } else { t.down_limit_kib };
            let now = list.first().map(of).filter(|n| list.iter().all(|t| of(t) == *n));
            let mut steps = STEPS.to_vec();
            if let Some(Some(n)) = now.filter(|n| n.is_some_and(|n| !STEPS.contains(&n))) {
                steps.push(n);
                steps.sort_unstable();
            }
            std::iter::once(None)
                .chain(steps.into_iter().map(Some))
                .map(|v| {
                    let hashes: Vec<String> = list.iter().map(|t| t.info_hash.clone()).collect();
                    let label = v.map_or_else(
                        || L("No limit", "Без предела").to_owned(),
                        |k| speed(u64::from(k) * 1024),
                    );
                    Pop::check(label, now == Some(v), false, move |this, _, cx| {
                        let keep: std::collections::HashMap<_, _> = this
                            .torrents_by(&hashes, cx)
                            .into_iter()
                            .map(|t| (t.info_hash, (t.up_limit_kib, t.down_limit_kib, t.peer_limit)))
                            .collect();
                        row_actions::bulk(
                            &this.model,
                            L(
                                "Couldn't change the speed limits",
                                "Не удалось сменить пределы скорости",
                            ),
                            keep.keys().cloned().collect(),
                            move |b, h| {
                                let (u, d, peers) = keep[h];
                                let (u, d) = if up { (v, d) } else { (u, v) };
                                b.set_torrent_limits(h, u, d, peers)
                            },
                            None,
                            cx,
                        );
                    })
                })
                .collect::<Vec<_>>()
        };
        let mut items = Vec::new();
        // Nothing left to download: that limit changes nothing.
        if list.iter().any(|t| !t.finished && t.kind == crate::api::Kind::Intake) {
            items.push(Pop::Title(L("Download", "Загрузка")));
            items.extend(lines(false));
            items.push(Pop::Sep);
        }
        items.push(Pop::Title(L("Upload", "Отдача")));
        items.extend(lines(true));
        Pop::sub(L("Speed limits", "Пределы скорости"), "gauge", items)
    }

    // ---- naming in the sidebar ------------------------------------------------------------------

    /// Opens the line where the name is typed, in its section of the sidebar.
    pub(super) fn name(&mut self, what: NameOf, window: &mut Window, cx: &mut Context<Self>) {
        use crate::layout::Section;
        let section = match what {
            NameOf::Category(_) | NameOf::RenameCategory(_) => Section::Categories,
            NameOf::Tag(_) | NameOf::RenameTag(_) => Section::Tags,
        };
        let l = self.layout(cx);
        if !l.side || l.folded(section) || l.hidden_sections.contains(&section) {
            self.edit_layout(cx, |l| {
                l.side = true;
                l.folded_sections.retain(|s| *s != section);
                l.hidden_sections.retain(|s| *s != section);
            });
        }
        let was = match &what {
            NameOf::RenameCategory(n) | NameOf::RenameTag(n) => n.clone(),
            _ => String::new(),
        };
        let hint = match &what {
            NameOf::Category(_) | NameOf::RenameCategory(_) => {
                L("Category name", "Название категории")
            }
            _ => L("Tag name", "Название метки"),
        };
        let input = cx.new(|cx| {
            let mut s = InputState::new(window, cx).placeholder(hint);
            s.set_value(was, window, cx);
            s
        });
        let sub = cx.subscribe_in(&input, window, |this, _, ev: &InputEvent, window, cx| {
            match ev {
                InputEvent::PressEnter { .. } => this.named(true, window, cx),
                // A click elsewhere keeps what was typed, as renaming in Explorer does.
                InputEvent::Blur => this.named(false, window, cx),
                _ => {}
            }
        });
        // After the menu that asked for it has given the focus back.
        let field = input.clone();
        super::after_menu(window, cx, move |window, cx| {
            field.update(cx, |s, cx| {
                s.focus(window, cx);
                s.select_all(window, cx);
            });
        });
        self.naming = Some(Naming {
            what,
            input,
            _sub: sub,
        });
        cx.notify();
    }

    fn stop_naming(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.naming.take().is_some() {
            window.focus(&self.table_focus, cx);
            cx.notify();
        }
    }

    /// Enter: the name is taken; an empty or an unchanged one changes nothing.
    fn named(&mut self, refocus: bool, window: &mut Window, cx: &mut Context<Self>) {
        let Some(n) = self.naming.take() else { return };
        let text = n.input.read(cx).value().trim().to_owned();
        if refocus {
            window.focus(&self.table_focus, cx);
        }
        cx.notify();
        if text.is_empty() {
            return;
        }
        match n.what {
            NameOf::Category(hashes) => {
                let there = categories(self.model.read(cx))
                    .into_iter()
                    .find(|c| c.to_lowercase() == text.to_lowercase());
                let name = there.clone().unwrap_or(text);
                if there.is_none() {
                    let new = Category::new(name.clone(), None);
                    self.save_categories(|v| v.push(new), cx);
                }
                let list = self.torrents_by(&hashes, cx);
                self.file_under(&list, Some(&name), cx);
            }
            NameOf::RenameCategory(from) if from != text => {
                if self.category.as_ref() == Some(&from) {
                    self.category = Some(text.clone());
                }
                let call = self.model.read(cx).backend().rename_category(&from, &text);
                self.model.update(cx, |m, cx| {
                    m.act(
                        L("Couldn't rename the category", "Не удалось переименовать категорию")
                            .to_owned(),
                        call,
                        cx,
                    )
                    .detach()
                });
            }
            NameOf::Tag(hashes) => {
                // One name: a comma parts tags in the other places they are typed.
                let list = self.torrents_by(&hashes, cx);
                let names = text.split(',').map(str::trim).filter(|s| !s.is_empty());
                let mut edits: Vec<TorrentMeta> = list.iter().map(meta).collect();
                for tag in names {
                    for m in &mut edits {
                        if !m.tags.iter().any(|x| x == tag) {
                            m.tags.push(tag.to_owned());
                        }
                    }
                }
                self.send_metas(edits, None, cx);
            }
            NameOf::RenameTag(from) if from != text => {
                let all = self.model.read(cx).snap.clone();
                let edits = all.map(|s| retagged(&s.torrents, &from, &text));
                if self.tag.as_ref() == Some(&from) {
                    self.tag = None;
                }
                self.send_metas(edits.unwrap_or_default(), None, cx);
            }
            NameOf::RenameCategory(_) | NameOf::RenameTag(_) => {}
        }
    }

    fn save_categories(&self, edit: impl FnOnce(&mut Vec<Category>), cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| {
            let Some(s) = m.engine_now() else { return };
            let mut next = s.categories.clone();
            edit(&mut next);
            let shown = next.clone();
            let _ = m.save_engine_settings(
                Lane::Settings,
                L("Couldn't save the categories", "Не удалось сохранить категории"),
                move |s| s.categories = shown.clone(),
                move |b| b.set_categories(next),
                cx,
            );
        });
    }

    /// The category goes (its torrents stay, without one); the toast brings it back.
    pub(super) fn remove_category(&mut self, name: String, cx: &mut Context<Self>) {
        let m = self.model.read(cx);
        let Some(s) = m.snap.as_deref() else { return };
        let was: Vec<Torrent> = s
            .torrents
            .iter()
            .filter(|t| t.category.as_deref() == Some(name.as_str()))
            .cloned()
            .collect();
        let old = s.settings.categories.clone();
        let listed = old.iter().any(|c| c.name == name);
        if listed {
            let gone = name.clone();
            self.save_categories(move |v| v.retain(|c| c.name != gone), cx);
        } else {
            self.file_under(&was, None, cx);
        }
        self.category = None;
        let text = match lang() {
            Lang::En => format!("Category “{name}” removed"),
            Lang::Ru => format!("Категория «{name}» удалена"),
        };
        let filed: Vec<crate::api::Filed> = was
            .iter()
            .map(|t| crate::api::Filed {
                info_hash: t.info_hash.clone(),
                category: name.clone(),
                auto_tmm: t.auto_tmm,
            })
            .collect();
        self.undo_toast(text, cx, move |m, cx| {
            let (old, filed) = (old.clone(), filed.clone());
            let call = m.backend().restore_categories(old, filed);
            m.act(
                L("Couldn't bring it back", "Не удалось вернуть").to_owned(),
                call,
                cx,
            )
            .detach();
        });
    }

    /// The tag goes from every torrent; the toast brings it back.
    pub(super) fn remove_tag(&mut self, tag: String, cx: &mut Context<Self>) {
        let Some(s) = self.model.read(cx).snap.clone() else { return };
        let edits = tagged(&s.torrents, &tag, false);
        let back: Vec<TorrentMeta> = s
            .torrents
            .iter()
            .filter(|t| t.tags.contains(&tag))
            .map(meta)
            .collect();
        if self.tag.as_ref() == Some(&tag) {
            self.tag = None;
        }
        self.send_metas(edits, None, cx);
        let text = match lang() {
            Lang::En => format!("Tag “{tag}” removed from {} torrents", back.len()),
            Lang::Ru => format!("Метка «{tag}» снята, раздач: {}", back.len()),
        };
        self.undo_toast(text, cx, move |m, cx| {
            let back = back.clone();
            row_actions::batch_in(
                m,
                L("Couldn't bring it back", "Не удалось вернуть"),
                |b| b.set_torrents_meta(back),
                None,
                cx,
            );
        });
    }

    fn undo_toast(
        &self,
        text: String,
        cx: &mut Context<Self>,
        undo: impl Fn(&mut AppModel, &mut Context<AppModel>) + 'static,
    ) {
        self.model.update(cx, |m, cx| {
            let action = ToastAction {
                label: L("Undo", "Отменить").to_owned(),
                run: std::rc::Rc::new(undo),
            };
            m.toast(text, ToastTone::Ok, Some(8), Some(action), cx);
        });
    }

    /// The line where a name is typed, as high as the items around it.
    pub(super) fn render_naming(&self, p: &Palette, cx: &mut Context<Self>) -> Option<AnyElement> {
        let n = self.naming.as_ref()?;
        Some(
            div()
                .id("cl-naming")
                .debug_selector(|| "cl-naming".to_owned())
                .key_context("ClassicNaming")
                .capture_key_down(cx.listener(|this, e: &gpui_kit::KeyDownEvent, window, cx| {
                    if e.keystroke.key == "escape" {
                        cx.stop_propagation();
                        this.stop_naming(window, cx);
                    }
                }))
                // Esc arrives as the window's own «close the top thing».
                .on_action(cx.listener(|this, _: &crate::app::CloseTop, window, cx| {
                    this.stop_naming(window, cx);
                }))
                .on_mouse_down(gpui_kit::MouseButton::Left, |_, window, _| {
                    window.prevent_default();
                })
                .h(px(29.))
                .flex()
                .items_center()
                .px(px(8.))
                .rounded(theme::r(7.))
                .bg(tok(p).card)
                .border_1()
                .border_color(theme::field_edge(true, p))
                .child(
                    div().flex_1().min_w_0().text_color(p.text).child(
                        Input::new(&n.input)
                            .appearance(false)
                            .bordered(false)
                            .h(px(26.))
                            .px_0()
                            .text_size(theme::fs(12.5)),
                    ),
                )
                .into_any_element(),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        api::{Kind, StateName},
        views::list::sort::tests::torrent,
    };

    fn with(name: &str, cat: Option<&str>, tags: &[&str]) -> Torrent {
        let mut t = torrent(name, Kind::Intake, StateName::Seeding);
        t.category = cat.map(str::to_owned);
        t.tags = tags.iter().map(|s| s.to_string()).collect();
        t
    }

    #[test]
    fn filing_and_tagging_touch_only_what_changes() {
        let mut named = with("a", Some("Films"), &["hd"]);
        named.display_name = Some("My film".into());
        let list = [named, with("b", None, &[])];
        let e = filed(&list, Some("Films"));
        assert_eq!(e.len(), 1);
        assert_eq!((e[0].hash.as_str(), e[0].category.as_deref()), ("b", Some("Films")));
        // Leaving a category keeps the name the owner gave and the tags.
        let e = filed(&list, None);
        assert_eq!(e.len(), 1);
        assert_eq!(e[0].name.as_deref(), Some("My film"));
        assert_eq!(e[0].tags, ["hd"]);
        assert!(tagged(&list, "hd", true).iter().all(|m| m.hash == "b"));
        assert_eq!(tagged(&list, "hd", false)[0].tags, Vec::<String>::new());
    }

    #[test]
    fn a_renamed_tag_meets_one_of_that_name_once() {
        let list = [with("a", None, &["old", "new", "x"]), with("b", None, &["old"]), with("c", None, &["x"])];
        let e = retagged(&list, "old", "new");
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].tags, ["new", "x"]);
        assert_eq!(e[1].tags, ["new"]);
        assert_eq!(tags(&list), ["new", "old", "x"]);
    }
}
