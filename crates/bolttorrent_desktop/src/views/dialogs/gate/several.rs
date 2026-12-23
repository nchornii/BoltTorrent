//! Several torrents at once: files dropped or picked together, links pasted together, whatever came
//! while the dialog was open. One list says of each what it is; one folder, one category and one
//! press are for all of them. A line opens its torrent to pick files, and leads back.
//!
//! The list is the model's: the torrent in `AppModel::gate` and the downloads behind it in
//! `AppModel::inbox`. What was found out and chosen of each is here (`one::One`). Air's come one
//! after another: each of them has a folder of its own to show.

use std::collections::HashSet;

use gpui_kit::{
    AnyElement, App, AsyncApp, Context, Div, InteractiveElement as _, IntoElement as _,
    ParentElement as _, SharedString, StatefulInteractiveElement as _, Styled as _, WeakEntity,
    Window, div, prelude::FluentBuilder as _, px,
};

use super::{
    GateView, files,
    here::{brings_trackers, how_it_is, show_action},
    one::{Id, One},
};
use crate::{
    api::{Kind, Source},
    format::bytes,
    i18n::{L, Lf, count, plural},
    model::{AppModel, Gate, ToastTone},
    present::{after_colon, engine_text},
    theme::{self, Palette, glyph},
    views::{
        details::ui,
        dialogs::{Btn, Size, btn, check, links, quick, scroll_thumb, svg_btn},
        have,
        list::viewport::line_key,
    },
};

/// Up to this many lines are drawn all; a longer list keeps a box of its own and draws only the
/// ones in sight.
const LINES_GROW: usize = 40;

impl GateView {
    pub(super) fn is_list(&self) -> bool {
        !self.all.is_empty()
    }

    /// The list itself is on screen, not one of its torrents.
    pub(super) fn on_list(&self) -> bool {
        self.is_list() && self.at.is_none()
    }

    // ---- following the model ------------------------------------------------------------------

    /// Takes what the model has for the dialog: a new opening starts over, a torrent that came
    /// joins those that are here, one that is dealt with goes. True for a new opening.
    pub(super) fn follow(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let m = self.model.read(cx);
        let Some(gate) = self.gate(m).cloned() else {
            if self.seen.take().is_some() {
                self.gate_gen += 1;
                // Closed: nothing more is looked for. Those that were begun early go on by
                // themselves (`start_early`).
                self.one.waits = false;
                self.all.iter_mut().for_each(|one| one.waits = false);
            }
            return false;
        };
        let known = |view: &Self| view.ones().filter_map(|one| one.source.clone()).collect::<Vec<_>>();
        let same = {
            let here = self.ones().filter_map(|one| one.source.as_ref());
            here.eq(m.gate_sources())
        };
        if same && self.seen.is_some() && gate.kind == self.kind {
            return false;
        }
        let wanted: Vec<Source> = m.gate_sources().cloned().collect();
        let known = known(self);
        let another = self.seen.is_none()
            || gate.kind != self.kind
            // Not one of those that are here: the next in Air's turn.
            || !known.is_empty() && !wanted.is_empty() && !wanted.iter().any(|s| known.contains(s));
        self.seen = Some(gate.clone());
        if another {
            self.reset(&gate, window, cx);
        }
        self.sort_out(wanted, cx);
        another
    }

    /// The dialog has these torrents now, in this order: the ones it knows with all that was
    /// chosen of them.
    fn sort_out(&mut self, wanted: Vec<Source>, cx: &mut Context<Self>) {
        let open = self.at.map(|_| self.one.id);
        self.leave_page(cx);
        let blank = self.blank(cx);
        let mut had: Vec<One> = std::mem::take(&mut self.all);
        had.insert(0, std::mem::replace(&mut self.one, blank));
        let (mut new, mut ones) = (Vec::new(), Vec::new());
        for source in wanted {
            match had.iter().position(|one| one.source.as_ref() == Some(&source)) {
                Some(i) => ones.push(had.swap_remove(i)),
                None => {
                    let id = self.new_id();
                    new.push(id);
                    ones.push(One::new(id, Some(source), cx));
                }
            }
        }
        if ones.len() == 1 {
            self.one = ones.remove(0);
            self.file_alone_by_masks(cx);
        } else if !ones.is_empty() {
            self.all = ones;
            if !self.cat_by_hand {
                // Each goes by its own category from here on.
                self.category.clear();
                self.usual_folder(cx);
            }
            if let Some(i) = open.and_then(|id| self.all.iter().position(|one| one.id == id)) {
                self.open_page(i, cx);
            }
        }
        for id in new {
            self.load(id, cx);
        }
        self.mark_doubles();
        if self.is_list() {
            self.file_list_by_masks(cx);
        }
        cx.notify();
    }

    pub(super) fn blank(&mut self, cx: &mut Context<Self>) -> One {
        let id = self.new_id();
        One::new(id, None, cx)
    }

    // ---- the page of one ----------------------------------------------------------------------

    fn open_page(&mut self, i: usize, cx: &mut Context<Self>) {
        self.leave_page(cx);
        std::mem::swap(&mut self.one, &mut self.all[i]);
        self.at = Some(i);
        self.body_scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
        self.files_scroll.set_offset(gpui_kit::point(px(0.), px(0.)));
        cx.notify();
    }

    /// Back to the list. A name being typed counts; one that cannot be is dropped with its box.
    pub(super) fn leave_page(&mut self, cx: &mut Context<Self>) {
        let Some(i) = self.at else { return };
        self.take_name(cx);
        self.one.names.look_again();
        self.one.finder = files::Finder::default();
        self.one.weight = self.one.ticked_bytes();
        self.at = None;
        std::mem::swap(&mut self.one, &mut self.all[i]);
        if !self.all[i].sel.is_empty() {
            // Files were picked in it: it is wanted.
            self.all[i].on |= self.all[i].error.is_none() && self.all[i].preview.is_some();
        }
        cx.notify();
    }

    // ---- what is ticked -----------------------------------------------------------------------

    /// Which lines have the torrent of one above: a file and its magnet, say.
    pub(super) fn mark_doubles(&mut self) {
        let doubles: HashSet<Id> = {
            let mut seen = HashSet::new();
            let known = self.ones().filter_map(|one| Some((one.id, one.preview.as_ref()?)));
            known.filter(|(_, p)| !seen.insert(p.info_hash.as_str())).map(|(id, _)| id).collect()
        };
        for one in std::iter::once(&mut self.one).chain(&mut self.all) {
            one.double = doubles.contains(&one.id);
        }
    }

    /// The files of one came. If it is in the list of the window already, it is ticked only where
    /// the settings give the trackers of such doubles to the one there, and it has new ones.
    pub(super) fn settle_twin(&mut self, id: Id, cx: &mut Context<Self>) {
        let m = self.model.read(cx);
        let merge = links::merges(m);
        let Some(one) = self.ones().find(|one| one.id == id) else { return };
        let twin = self.twin_of(one, m).zip(one.preview.as_ref());
        let gives = twin.is_some_and(|(t, p)| {
            brings_trackers(p, one.source.as_ref().map_or("", |s| s.key()), t)
        });
        let on = one.on && (twin.is_none() || merge && gives);
        if let Some(one) = self.one_mut(id) {
            (one.on, one.gives) = (on, gives);
        }
    }

    /// Once all are known and one category wants every one of them, it is the dialog's, and its
    /// folder is on the card: they all go there.
    pub(super) fn file_list_by_masks(&mut self, cx: &mut Context<Self>) {
        if self.cat_by_hand || self.ones().any(|one| one.sought()) {
            return;
        }
        let common = {
            let new = |one: &&One| one.preview.as_ref().is_some_and(|p| p.already.is_none());
            let mut wanted = self.ones().filter(new).map(|one| one.filed.as_str());
            let first = wanted.next().unwrap_or_default();
            if wanted.all(|w| w == first) { first.to_owned() } else { String::new() }
        };
        if self.category != common {
            self.category = common;
            self.usual_folder(cx);
        }
    }

    /// It can be ticked: nothing is against it.
    fn can_go(&self, one: &One, m: &AppModel) -> bool {
        match &one.preview {
            _ if one.refused.is_some() => true,
            _ if one.error.is_some() => false,
            None => one.is_sure_link(),
            Some(_) if one.double => false,
            Some(_) => match self.twin_of(one, m) {
                Some(_) => one.gives,
                None => !one.sel.is_empty(),
            },
        }
    }

    /// Goes with the press.
    fn goes(&self, one: &One, m: &AppModel) -> bool {
        one.on && self.can_go(one, m)
    }

    /// What a line says of its torrent, and whether something is wrong with it.
    fn said(&self, one: &One, cx: &App) -> (String, bool) {
        if let Some(why) = one.refused.as_ref().or(one.error.as_ref()) {
            return match one.page {
                true => (L("a web page, not a file", "это страница, а не файл").to_owned(), true),
                false => (why.clone(), true),
            };
        }
        let calm = |text: &str| (text.to_owned(), false);
        let Some(p) = &one.preview else {
            return calm(if one.is_link() && !one.is_sure_link() {
                L("looking at what is there…", "смотрим, что там…")
            } else if one.is_link() {
                L("looking for the files…", "ищем файлы…")
            } else {
                L("reading…", "читаем…")
            });
        };
        if one.double {
            return calm(L("the same as one above", "то же, что выше"));
        }
        if let Some(t) = self.twin_of(one, self.model.read(cx)) {
            let mut here = Lf!("already in the list, {how}", "уже в списке, {how}", how = how_it_is(t));
            if one.gives && one.on {
                here.push_str(L(" · its new trackers will be added", " · добавим новые трекеры"));
            }
            return (here, false);
        }
        if one.sel.is_empty() {
            return calm(L("no files ticked", "не отмечен ни один файл"));
        }
        let (n, all) = (one.sel.len(), p.files.len());
        let mut text = if let Some(d) = &p.direct {
            // A file from a link (issue #46): where it comes from says more than "1 file".
            d.host.clone()
        } else if n == all {
            count(all as u64, ["file", "files"], ["файл", "файла", "файлов"])
        } else {
            Lf!(
                "{n} of {files}",
                "{n} из {files}",
                files = count(all as u64, ["file", "files"], ["файла", "файлов", "файлов"]),
            )
        };
        // What is said of all of them is not said of each.
        let category = if self.cat_by_hand { "" } else { one.filed.as_str() };
        if !category.is_empty() && category != self.category {
            text.push_str(&Lf!(" · category {category}", " · категория {category}"));
        }
        // Not where the others go: the category has a folder of its own.
        let folder = self.folder_for(one, cx);
        if folder != self.folder {
            text.push_str(&format!(" · {folder}"));
        }
        (text, false)
    }

    /// What the ticked files of one weigh. Those of the open page are being ticked right now.
    fn weight_of(&self, one: &One) -> u64 {
        let open = self.at.is_some() && one.id == self.one.id;
        if open { one.ticked_bytes() } else { one.weight }
    }

    /// What the ticked torrents take in the dialog's folder. One whose category has a folder of
    /// its own goes elsewhere.
    pub(super) fn weight_of_list(&self, cx: &Context<Self>) -> u64 {
        let here = |one: &&One| {
            one.on
                && one.preview.as_ref().is_some_and(|p| p.already.is_none())
                && self.folder_for(one, cx) == self.folder
        };
        self.ones().filter(here).map(|one| self.weight_of(one)).sum()
    }

    // ---- adding -------------------------------------------------------------------------------

    /// «Скачать»: what is known is added now, one after another as they stand; what is still
    /// looked for goes on without the dialog, and what is not ticked is let go. One the engine
    /// refuses stays, with the reason.
    pub(super) fn start_all(&mut self, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        self.leave_page(cx);
        let (mut early, mut now, mut done) = (Vec::new(), Vec::new(), Vec::new());
        for one in &self.all {
            if !self.goes(one, self.model.read(cx)) {
                // Nobody wants it; one whose files were not found stays, to be tried again, and
                // so does an address that has not answered yet.
                let waited = one.on && one.preview.is_none();
                done.extend(one.source.clone().filter(|_| one.error.is_none() && !waited));
                continue;
            }
            if one.preview.is_none() {
                early.push(one.id);
                done.extend(one.source.clone());
                continue;
            }
            let Some(mut req) = self.request(one, cx) else { continue };
            let merges = one.preview.as_ref().is_some_and(|p| p.already.is_some());
            if merges {
                req.opts.merge_trackers = Some(true);
            }
            let name = one.preview.as_ref().map(|p| p.name.clone()).unwrap_or_default();
            now.push((one.id, req, name, merges));
        }
        let keep = self.keeps_folder(cx).then(|| self.folder.clone());
        self.start_early(&early, cx);
        self.busy = true;
        cx.notify();
        let (model, gate_gen) = (self.model.clone(), self.gate_gen);
        let backend = model.read(cx).backend();
        let apart = self.apart;
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let mut first = None;
            for (id, req, name, merges) in now {
                let source = req.source.clone();
                let answer = backend.add(req).await;
                match answer {
                    Ok(hash) => {
                        done.push(source.clone());
                        model.update(cx, |m, cx| {
                            have::added(m, &source, &hash);
                            let unseen = apart && !m.shown;
                            if merges {
                                if unseen {
                                    return;
                                }
                                let text = quick::merged_text(&name);
                                m.toast(text, ToastTone::Ok, None, Some(show_action(hash)), cx);
                                return;
                            }
                            if let Some(folder) = &keep {
                                m.remember_add_folder(folder, cx);
                            }
                            first.get_or_insert(hash);
                            if unseen {
                                return;
                            }
                            let words = crate::model_toasts::added_words;
                            m.toast_joined("added", name, ToastTone::Ok, None, None, words, cx);
                        });
                    }
                    Err(e) => {
                        let why = after_colon(&engine_text(&format!("{e:#}")));
                        let stays = this.update(cx, |this, _| {
                            let same = this.gate_gen == gate_gen;
                            this.one_mut(id).filter(|_| same).map(|one| {
                                one.refused = Some(why.clone());
                                one.on = false;
                            })
                        });
                        if !matches!(stays, Ok(Some(()))) {
                            // The dialog was closed meanwhile: nobody would read it there.
                            model.update(cx, |m, cx| links::tell_failed(m, source, &why, cx));
                        }
                    }
                }
            }
            let same = this
                .update(cx, |this, cx| {
                    let same = this.gate_gen == gate_gen;
                    this.busy &= !same;
                    cx.notify();
                    same
                })
                .unwrap_or(false);
            if same {
                model.update(cx, |m, cx| {
                    m.leave_gate(&done, cx);
                    if let Some(hash) = first {
                        m.set_mode(Kind::Intake, cx);
                        m.select(Some(hash), cx);
                    }
                });
            }
        })
        .detach();
    }

    /// The way of all of them, while seeding through a VPN is on: Air takes them one by one.
    pub(super) fn send_all(&mut self, kind: Kind, cx: &mut Context<Self>) {
        self.leave_page(cx);
        self.model.update(cx, |m, cx| {
            let from = m.gate.as_ref().map(|g| g.kind);
            m.gate = m.gate.take().map(|g| Gate { kind, ..g });
            for (k, _) in m.inbox.iter_mut().filter(|(k, _)| Some(*k) == from) {
                *k = kind;
            }
            cx.notify();
        });
    }

    // ---- drawing ------------------------------------------------------------------------------

    /// «5 торрентов», and under it how much that is.
    pub(super) fn list_head(&self) -> (SharedString, Option<SharedString>) {
        let n = self.all.len() as u64;
        let title = count(n, ["torrent", "torrents"], ["торрент", "торрента", "торрентов"]);
        let sought = self.ones().filter(|one| one.sought() && one.is_link()).count() as u64;
        let known = self.ones().filter_map(|one| one.preview.as_ref());
        let size: u64 = known.map(|p| p.total_bytes).sum();
        let sub = match sought {
            0 => bytes(size),
            _ if size == 0 => L("Looking for the files…", "Ищем файлы…").to_owned(),
            s => Lf!(
                "{size}, the files of {s} more are being looked for",
                "{size}, ещё {s} {ru_seek} файлы",
                size = bytes(size),
                ru_seek = plural(s, [""; 2], ["ищет", "ищут", "ищут"]),
            ),
        };
        (title.into(), Some(sub.into()))
    }

    /// Beside the button: how many of them go, when it is not all.
    pub(super) fn list_summary(&self, on: usize, size: u64) -> String {
        let all = self.all.len();
        match on {
            0 => L("Tick at least one", "Отметьте хотя бы один").to_owned(),
            _ if on == all => String::new(),
            _ if size == 0 => Lf!("{on} of {all}", "{on} из {all}"),
            _ => Lf!("{on} of {all}, {size}", "{on} из {all}, {size}", size = bytes(size)),
        }
    }

    /// How many go with the press, and how much they weigh.
    pub(super) fn going(&self, cx: &App) -> (usize, u64) {
        let m = self.model.read(cx);
        let of = self.ones().filter(|one| self.goes(one, m)).map(|one| self.weight_of(one));
        of.fold((0, 0), |(n, sum), weight| (n + 1, sum + weight))
    }

    /// The way back, over the files of one of them.
    pub(super) fn render_back(&self, p: &Palette, cx: &mut Context<Self>) -> Option<Div> {
        self.at?;
        let words = L("All torrents", "Все торренты");
        Some(
            div().flex().ml(px(-10.)).mb(px(4.)).child(
                svg_btn("g-back", Btn::Quiet, Size::Sm, "chevron-left", words, false, p)
                    .on_click(cx.listener(|this, _, _, cx| this.leave_page(cx))),
            ),
        )
    }

    /// The lines, and under them the way to more.
    pub(super) fn render_all(
        &self,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Div {
        let grows = self.all.len() <= LINES_GROW;
        let scroll = self.files_scroll.clone();
        let rows = if grows {
            let rows: Vec<AnyElement> =
                (0..self.all.len()).map(|i| self.one_row(i, p, cx)).collect();
            div().children(rows)
        } else {
            let key = |i: usize| line_key(format!("{:?}", self.all[i].id));
            let part = self.file_lines.part(&scroll, self.all.len(), 48., key, None, window);
            let drawn = part.range.clone().map(|i| (key(i), self.one_row(i, p, cx))).collect();
            self.file_lines.list(part, drawn, &scroll, cx.entity_id())
        };
        let list = div()
            .mt(px(14.))
            .relative()
            .flex_shrink_0()
            .rounded(theme::r(8.))
            .border_1()
            .border_color(p.line)
            .overflow_hidden()
            .flex()
            .flex_col()
            .when(!grows, |d| d.h(px(384.)))
            .child(if grows {
                div().id("g-all-list").py(px(4.)).child(rows)
            } else {
                div()
                    .id("g-all-list")
                    .track_scroll(&scroll)
                    .flex_1()
                    .min_h_0()
                    .overflow_y_scroll()
                    .py(px(4.))
                    .child(rows)
            })
            .when(!grows, |d| d.children(scroll_thumb(&scroll, p.line_2)));
        let paste = L("or paste a link: Ctrl+V", "или вставьте ссылку: Ctrl+V");
        div().flex_shrink_0().child(list).child(
            div()
                .mt(px(8.))
                .flex()
                .flex_wrap()
                .items_center()
                .gap_x(px(6.))
                .text_size(theme::fs(12.))
                .text_color(p.text_3)
                .child(
                    btn(
                        "g-more-files",
                        Btn::Quiet,
                        Size::Sm,
                        Some(glyph::ADD),
                        L("Another .torrent…", "Ещё .torrent…"),
                        false,
                        p,
                    )
                    .on_click(cx.listener(|this, _, _, cx| this.pick_torrents(cx))),
                )
                .child(crate::keys::shown(paste)),
        )
    }

    /// One torrent of the list: its tick, what it is, how big, and the way into it.
    fn one_row(&self, i: usize, p: &Palette, cx: &mut Context<Self>) -> AnyElement {
        let one = &self.all[i];
        let id = one.id;
        let (said, bad) = self.said(one, cx);
        let can_go = self.can_go(one, self.model.read(cx));
        let on = one.on && can_go;
        let name = match &one.preview {
            Some(p) if !p.name.is_empty() => p.name.clone(),
            _ => one.source.as_ref().map(links::name_of).unwrap_or_default(),
        };
        let words = div()
            .min_w_0()
            .child(
                div()
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis_middle()
                    .text_color(if on { p.text } else { p.text_2 })
                    .child(name),
            )
            .child(
                div()
                    .text_size(theme::fs(12.))
                    .line_height(theme::fs(16.))
                    .text_color(if bad { p.red } else { p.text_3 })
                    .child(said),
            );
        let known = one.preview.is_some();
        let opens = one.preview.as_ref().is_some_and(|p| p.already.is_none());
        let size = one.preview.as_ref().map(|_| bytes(one.weight)).unwrap_or_default();
        let hover = p.raise;
        let button = |name: &str, g: char, label: &str| {
            let id: SharedString = format!("g-one-{name}-{i}").into();
            let selector = id.to_string();
            ui::icon_button(id, g, false, label, p)
                .flex_shrink_0()
                .debug_selector(move || selector)
        };
        div()
            .id(SharedString::from(format!("g-one-{i}")))
            .debug_selector(move || format!("g-one-{i}"))
            .flex()
            .items_center()
            .gap(px(8.))
            .pl(px(12.))
            .pr(px(8.))
            .py(px(5.))
            .min_h(px(46.))
            .text_size(theme::fs(13.))
            .line_height(theme::fs(18.))
            .hover(move |s| s.bg(hover))
            .map(|row| {
                if !can_go {
                    let tick = theme::check_box(false, false, p).opacity(0.4);
                    return row.child(tick).child(words.flex_1().ml(px(2.)));
                }
                row.child(
                    check(SharedString::from(format!("g-one-ck-{i}")), on, false, words, p)
                        .flex_1()
                        .on_click(cx.listener(move |this, _, _, cx| {
                            if let Some(one) = this.one_mut(id) {
                                one.on = !on;
                                one.refused = None;
                            }
                            cx.notify();
                        })),
                )
            })
            .when(known, |row| {
                row.child(
                    div()
                        .flex_shrink_0()
                        .text_size(theme::fs(12.))
                        .font_features(theme::tnum())
                        .text_color(p.text_3)
                        .child(size),
                )
            })
            .when(one.error.is_some() && !one.page, |row| {
                row.child(
                    button("again", glyph::REFRESH, L("Retry", "Повторить"))
                        .on_click(cx.listener(move |this, _, _, cx| this.load(id, cx))),
                )
            })
            .when_some(one.source.clone().filter(|_| one.page), |row, page| {
                row.child(
                    button("page", glyph::OPEN, links::open_page_label())
                        .on_click(move |_, _, cx| crate::views::rss::open_web(page.key(), cx)),
                )
            })
            .when(opens, |row| {
                row.child(
                    button("open", glyph::CHEVRON_RIGHT, L("Pick files", "Выбрать файлы"))
                        .on_click(cx.listener(move |this, _, _, cx| this.open_page(i, cx))),
                )
            })
            // Its place is held: the sizes stand one under another.
            .when(!opens && one.error.is_none(), |row| row.child(div().w(px(30.))))
            .into_any_element()
    }
}
