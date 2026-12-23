//! «Изменено вами»: the rows that are not as installed, and «Вернуть всё», one row after another.

use super::*;
use crate::theme::Words as _;

/// «Вернуть всё» of «Изменено вами», one row at a time: a row's reset is found when the page is
/// drawn, so the next one goes once the one before reads as done (or after `BULK_PATIENCE`
/// looks).
pub(super) struct Bulk {
    /// The rows still to put back, in order.
    pub(super) todo: Vec<SharedString>,
    /// The row being put back and how many looks it has had.
    pub(super) current: Option<(SharedString, u32)>,
    /// What «Отменить» runs for each change made, in order.
    pub(super) undos: Vec<Undo>,
    /// How many rows went back to their defaults.
    pub(super) done: usize,
}

/// How often «Вернуть всё» looks whether the row it put back took, and how many looks it
/// waits before it goes on.
const BULK_STEP: Duration = Duration::from_millis(80);

const BULK_PATIENCE: u32 = 20;

impl SettingsView {
    /// «Изменено вами» gives way to a section (or the search).
    pub(super) fn leave_changed_view(&mut self) {
        if self.changed_view {
            self.changed_view = false;
            self.help_open = None;
            self.scroll.set_offset(point(px(0.), px(0.)));
        }
    }

    /// Opens «Изменено вами»: every row whose value is not the default, from every section.
    pub(super) fn open_changed_view(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.search_query.is_empty() {
            self.search_query.clear();
            self.find_ask = Rc::default();
            if let Some(st) = self.search.clone() {
                st.update(cx, |st, cx| st.set_value("", window, cx));
            }
        }
        window.focus(&self.focus.handle, cx);
        self.changed_view = true;
        self.help_open = None;
        self.menus.close();
        self.scroll.set_offset(point(px(0.), px(0.)));
        // The rows of the pages that load what they show must be there to be listed.
        self.load_for_search(cx);
        cx.notify();
    }

    /// The rows of every section whose value is not the default (the pages are built in a
    /// changed pass, as the search builds them), in the order of the menu.
    pub(super) fn changed_rows(
        &mut self,
        app: &AppSettings,
        snap: &Snapshot,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<(SettingsSection, Vec<ui::Row>)> {
        let mut out = Vec::new();
        for s in menu_order() {
            if !row_search(s) {
                continue;
            }
            ui::changed_begin();
            let _ = self.page(s, app, snap, p, window, cx);
            let rows = ui::changed_end();
            if !rows.is_empty() {
                out.push((s, rows));
            }
        }
        out
    }

    /// Keeps the rows a frame found changed (the steps of «Вернуть всё» read them).
    pub(super) fn keep_changed(&mut self, list: &[(SettingsSection, Vec<ui::Row>)]) {
        self.changed_resets = list
            .iter()
            .flat_map(|(_, rows)| rows)
            .filter_map(|r| r.reset().map(|f| (r.id().clone(), f)))
            .collect();
    }

    /// The rows not at their defaults as the last frame found them, by id, with what puts
    /// each back.
    fn changed_now(&self) -> HashMap<SharedString, ui::Reset> {
        self.changed_resets.iter().cloned().collect()
    }

    /// «Вернуть всё»: every changed row goes back to its default, one after another; then
    /// the toast «Возвращено: N · Отменить».
    fn start_reset_all(&mut self, cx: &mut Context<Self>) {
        if self.bulk.is_some() {
            return;
        }
        let todo: Vec<SharedString> = self.changed_resets.iter().map(|(id, _)| id.clone()).collect();
        if todo.is_empty() {
            return;
        }
        self.saved = None;
        self.bulk = Some(Bulk {
            todo,
            current: None,
            undos: Vec::new(),
            done: 0,
        });
        self.run_bulk(cx);
    }

    /// «Отменить» after «Вернуть всё»: every change is taken back, the last one first, so that
    /// rows saved together (both speed limits, the switches of one network) end as they were.
    pub(super) fn start_undo_all(&mut self, undos: Vec<Undo>, cx: &mut Context<Self>) {
        if self.bulk.is_some() {
            return;
        }
        self.undoing = true;
        for undo in undos.into_iter().rev() {
            undo(self, cx);
        }
        self.undoing = false;
        cx.notify();
    }

    /// Steps the bulk change every `BULK_STEP` until it is done.
    fn run_bulk(&mut self, cx: &mut Context<Self>) {
        let Some(handle) = self.window_handle else {
            self.bulk = None;
            return;
        };
        cx.notify();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            loop {
                let step = cx.update_window(handle, |_, _, cx| {
                    this.update(cx, |this, cx| {
                        let reset = this.bulk_step(cx);
                        (reset, this.bulk.is_some())
                    })
                });
                let Ok(Ok((reset, going))) = step else { break };
                if let Some(f) = reset {
                    // Outside the view's update: a row's reset updates the view itself.
                    let click = ClickEvent::Keyboard(Default::default());
                    let _ = cx.update_window(handle, |_, window, cx| f(&click, window, cx));
                }
                if !going {
                    break;
                }
                cx.background_executor().timer(BULK_STEP).await;
            }
        })
        .detach();
    }

    /// One look at the bulk change: the next row's reset to run (outside this update), or
    /// None while the last one has not taken yet.
    fn bulk_step(&mut self, cx: &mut Context<Self>) -> Option<ui::Reset> {
        self.bulk.as_ref()?;
        // The next frame finds the rows again for the step after this one.
        cx.notify();
        let changed = self.changed_now();
        let b = self.bulk.as_mut()?;
        if let Some((id, looks)) = b.current.as_mut() {
            if changed.contains_key(id) && *looks < BULK_PATIENCE {
                *looks += 1;
                return None;
            }
            if !changed.contains_key(id) {
                b.done += 1;
            }
            b.current = None;
        }
        while !b.todo.is_empty() {
            let id = b.todo.remove(0);
            if let Some(f) = changed.get(&id) {
                b.current = Some((id, 0));
                return Some(f.clone());
            }
        }
        self.finish_reset_all(cx);
        None
    }

    /// Settings closed during «Вернуть всё»: the rows left go back at once, and the window's own
    /// toast offers to take it all back (the card with its toast is gone).
    pub(super) fn finish_reset_closed(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(b) = self.bulk.as_mut() else { return };
        let changed: HashMap<SharedString, ui::Reset> =
            self.changed_resets.iter().cloned().collect();
        let rest: Vec<ui::Reset> = std::mem::take(&mut b.todo)
            .iter()
            .filter_map(|id| changed.get(id).cloned())
            .collect();
        b.done += rest.len() + usize::from(b.current.take().is_some());
        let this = cx.weak_entity();
        window.defer(cx, move |window, cx| {
            let click = ClickEvent::Keyboard(Default::default());
            for f in rest {
                f(&click, window, cx);
            }
            let _ = this.update(cx, |this, cx| {
                let Some(b) = this.bulk.take() else { return };
                let undos = RefCell::new(Some(b.undos));
                let view = cx.weak_entity();
                let undo = ToastAction::undo(move |_, cx| {
                    let Some(undos) = undos.take() else { return };
                    let view = view.clone();
                    cx.defer(move |cx| {
                        let _ = view.update(cx, |v, cx| v.start_undo_all(undos, cx));
                    });
                });
                let text = Lf!("Reset to default: {done}", "Возвращено как было: {done}", done = b.done);
                this.model.update(cx, |m, cx| {
                    m.toast(text, ToastTone::Ok, Some(8), Some(undo), cx);
                });
            });
        });
    }

    /// Every row is back: the toast names how many, and «Отменить» brings them all back.
    fn finish_reset_all(&mut self, cx: &mut Context<Self>) {
        let Some(b) = self.bulk.take() else { return };
        let n = b.done;
        let undos = b.undos;
        let name = Lf!("Reset to default: {n}", "Возвращено как было: {n}");
        self.show_saved(
            Some(name.into()),
            true,
            Box::new(move |this: &mut Self, cx: &mut Context<Self>| this.start_undo_all(undos, cx)),
            cx,
        );
    }

    /// The body of «Изменено вами»: what it is and «Вернуть всё», then the changed rows of
    /// each section under its crumb, each with «Вернуть»; or, when nothing is changed, a line
    /// that says so.
    pub(super) fn changed_body(
        &mut self,
        found: Vec<(SettingsSection, Vec<ui::Row>)>,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        if found.is_empty() {
            return div()
                .pt(px(70.))
                .px(px(40.))
                .col()
                .items_center()
                .gap(px(8.))
                .text_color(p.text_2)
                .child(
                    div()
                        .size(px(48.))
                        .rounded_full()
                        .bg(p.raise_2)
                        .middle()
                        .child(theme::svg_icon("circle-check", 20., p.text_2)),
                )
                .child(
                    div()
                        .text(15., 20.)
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(p.text)
                        .child(L("Everything is as installed", "Всё как после установки")),
                )
                .child(
                    div()
                        .text(12.5, 18.)
                        .child(L(
                            "Settings you change will be listed here.",
                            "Здесь появятся настройки, которые вы поменяли",
                        )),
                );
        }
        let busy = self.bulk.is_some();
        let top = div()
            .mt(px(18.))
            .mx(px(2.))
            .row(14.)
            .child(
                div()
                    .rest()
                    .text(12.5, 18.)
                    .text_color(p.text_2)
                    .child(help::nb(L(
                        "Settings that differ from a new install. “Reset” on a row puts back only that one.",
                        "Настройки, которые отличаются от значений после установки. «Вернуть» у строки возвращает только её",
                    ))),
            )
            .child(
                ui::button_if(
                    "set-reset-all",
                    Some("undo-2"),
                    if busy {
                        L("Resetting…", "Возвращаю…")
                    } else {
                        L("Reset all", "Вернуть всё")
                    },
                    !busy,
                    p,
                )
                .when(!busy, |b| {
                    b.on_click(
                        cx.listener(|this, _, _, cx| this.start_reset_all(cx)),
                    )
                }),
            );
        let mut body = div().col().child(top);
        for (s, rows) in found {
            let words = ui::crumb_words(group_of(s), s.label(), p);
            let rows = ui::card(ui::draw_changed(rows, p), p);
            let frame = ui::group_frame(Some(section_svg(s)), words, None, None, rows, p);
            body = body.child(ui::part(s.label(), false, frame, p));
        }
        body
    }
}
