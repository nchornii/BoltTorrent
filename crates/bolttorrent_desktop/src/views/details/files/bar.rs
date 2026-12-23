//! What stands over the files: the search, the order, the ticks and what they do.

use super::*;

impl DetailsView {
    /// Classic's header over the file list, its columns over the lines' cells: a name orders
    /// the files by it, a second click turns the order round, an arrow shows which way.
    pub(super) fn files_head(
        &self,
        id: &str,
        order: FileOrder,
        editable: bool,
        media: bool,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let act_w = act_width(editable, media);
        // (key, width (None: what is left), right-aligned), as `file_row` lays its cells out.
        let mut cols: Vec<(Option<FileKey>, Option<f32>, bool)> = vec![
            (Some(FileKey::Name), None, false),
            (Some(FileKey::Progress), Some(done_w()), false),
        ];
        if act_w > 0. {
            // Air's place for ▶ has no name: its files have no priority.
            cols.push((editable.then_some(FileKey::Priority), Some(act_w), false));
        }
        // «Priority» over the select, which stands at the end of its place, before ▶'s.
        let prio_at = act_w - prio_width() - if media { 32. } else { 0. };
        cols.push((Some(FileKey::Size), Some(size_w()), true));
        if editable {
            cols.push((Some(FileKey::Left), Some(size_w()), true));
        }
        let mut head = div()
            .flex_shrink_0()
            .row(8.)
            .h(px(HEAD_H))
            .pl(px(24.))
            .pr(px(12.))
            .border_b_1()
            .border_color(p.line)
            .whitespace_nowrap()
            .text_size(crate::theme::fs(11.5))
            .text_color(p.text_3)
            .font_weight(FontWeight::NORMAL);
        for (key, w, right) in cols {
            let cell = div()
                .h_full()
                .row(3.)
                .overflow_hidden()
                .when(right, |d| d.justify_end())
                .map(|d| match w {
                    None => d.rest(),
                    Some(w) => d.w(px(w)).flex_shrink_0(),
                });
            let Some(key) = key else {
                head = head.child(cell);
                continue;
            };
            // The column it is ordered by says so in colour, not weight: its neighbours stay.
            let on = order.by == key;
            let arrow = on.then(|| {
                let way = if order.descending() {
                    "chevron-down"
                } else {
                    "chevron-up"
                };
                crate::theme::svg_icon(way, 12., p.text).flex_shrink_0()
            });
            let (hover, press) = (p.text_2, p.text);
            let next = order.pick(key);
            let sel = format!("ft-th-{key:?}");
            let cell = cell.when(key == FileKey::Priority, |d| d.pl(px(prio_at.max(0.))));
            head = head.child(
                cell.id(SharedString::from(format!("{id}-{key:?}")))
                    .debug_selector(move || sel.clone())
                    .cursor_pointer()
                    .when(on, |d| d.text_color(p.text))
                    .when(!on, |d| d.hover(move |s| s.text_color(hover)))
                    .active(move |s| s.text_color(press))
                    .child(key.label())
                    .children(arrow)
                    .on_click(cx.listener(move |this, _, _, cx| {
                        this.model.update(cx, |m, cx| m.set_file_order(next, cx));
                    })),
            );
        }
        head.into_any_element()
    }

    /// Classic's header pinned over the top of the pane while the one over the lines is
    /// scrolled out of sight; None while it is in sight (or in Tablo, which has none).
    pub(in crate::views::details) fn files_pinned_head(
        &self,
        t: &Torrent,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if p.look == crate::prefs::Look::Tablo {
            return None;
        }
        let tree = self.file_tree.as_ref()?;
        // Where the header over the lines begins in the pane's content (it stands right above
        // them), and how far the content is scrolled.
        let at = self.file_lines.top() - HEAD_H;
        let scrolled = -self.scroll.offset().y.as_f32();
        if at <= 0. || scrolled <= at {
            return None;
        }
        let editable = t.kind == Kind::Intake;
        let order = self.file_order(t, cx);
        let head = self.files_head("ft-thp", order, editable, tree.media, p, cx);
        Some(
            div()
                .absolute()
                .top_0()
                .left_0()
                .right_0()
                .bg(p.window_bg())
                .child(head)
                .into_any_element(),
        )
    }

    /// The line over the files: a tick for all of them that a download is asked for (with a filter,
    /// for those it finds), how many there are, Tablo's order, and ▶ for the whole as a playlist.
    /// The filter has a line of its own, and only where there is something to look through. What
    /// can be done with one file shows on its line under the pointer.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn files_bar(
        &self,
        t: &Torrent,
        all: usize,
        found: &Rc<Vec<u32>>,
        q: &str,
        (compact, order, media): (bool, FileOrder, bool),
        q_box: Option<&gpui_kit::Entity<gpui_kit::component::input::InputState>>,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let editable = t.kind == Kind::Intake;
        let shown = if q.is_empty() {
            count(all as u64, ["file", "files"], ["файл", "файла", "файлов"])
        } else {
            Lf!("{found} of {all}", "{found} из {all}", found = found.len())
        };
        let words = div()
            .whitespace_nowrap()
            .text_size(crate::theme::fs(12.))
            .font_features(crate::theme::tnum())
            .text_color(p.text_2)
            .child(shown);
        // The tick stands over those of the files. Without a filter the ticks are counted already:
        // a torrent may have ten thousand of them.
        let of = (!q.is_empty()).then(|| found.clone());
        let (n, ticked) = match (&of, &self.sel) {
            (Some(of), Some(sel)) => (of.len(), of.iter().filter(|i| sel.contains(i)).count()),
            (None, Some(sel)) => (all, sel.len()),
            (_, None) => (0, 0),
        };
        let lead = if editable && n > 0 {
            let every = ticked == n;
            let tip = if every {
                L("Untick all", "Снять все")
            } else {
                L("Tick all", "Отметить все")
            };
            div()
                .named("ft-all")
                .row(8.)
                .cursor_pointer()
                .key_stop()
                .child(check_box(every, ticked > 0 && !every, p))
                .child(words)
                .tooltip(ui::tip(tip))
                .on_click(cx.listener(move |this, _, _, cx| {
                    let files = match &of {
                        Some(of) => of.to_vec(),
                        None => this.files.iter().flatten().map(|f| f.index).collect(),
                    };
                    this.set_ticks(&files, !every, cx)
                }))
                .into_any_element()
        } else {
            words.into_any_element()
        };
        let mut bar = div()
            .flex()
            .items_center()
            .flex_wrap()
            .gap(px(8.))
            // Classic's lines begin further in, under their columns' names.
            .pl(px(if compact { 16. } else { 24. }))
            .pr(px(if compact { 16. } else { 12. }))
            .py(px(6.))
            .child(div().flex_grow(1.).flex_shrink_0().child(lead));
        if compact && all > 1 {
            bar = bar.child(self.files_order_tools(editable, order, window, p, cx));
        }
        // Where there is no room for it, «⋯» at the foot has it.
        if media && !self.tight() {
            let h = t.info_hash.clone();
            bar = bar.child(
                icon_button(
                    "dt-playlist",
                    glyph::PLAYER,
                    true,
                    L("Open playlist in player", "Плейлист в плеере"),
                    p,
                )
                .debug_selector(|| "dt-playlist".into())
                .on_click(cx.listener(move |this, _, _, cx| {
                    let h = h.clone();
                    this.fire(
                        L("Couldn't open the player", "Не удалось открыть плеер"),
                        move |b| b.open_in_player(&h, None),
                        cx,
                    );
                })),
            );
        }
        // Nine files are read faster than a word is typed.
        let filter = q_box.filter(|_| all >= FILTER_FROM || !q.is_empty()).map(|b| {
            let focused = b.focus_handle(cx).is_focused(window);
            div().px(px(16.)).pt(px(6.)).child(ui::input(b, focused, p).max_w(px(420.)))
        });
        div().col().children(filter).child(bar).into_any_element()
    }

    /// Tablo's order of the files, narrow enough for the panel: what by (a select) and which
    /// way round (↑ ↓, a press turns it).
    fn files_order_tools(
        &self,
        editable: bool,
        order: FileOrder,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let keys: Vec<FileKey> = FileKey::ALL
            .into_iter()
            .filter(|k| editable || k.for_air())
            .collect();
        let choices = keys
            .iter()
            .map(|k| (k.label().to_owned(), *k == order.by))
            .collect();
        let pick: OnPick = Rc::new(move |this: &mut Self, i: usize, cx: &mut Context<Self>| {
            let Some(by) = keys.get(i).copied() else {
                return;
            };
            // Another key starts its own way round; the same one stays as it is.
            let next = if by == order.by {
                order
            } else {
                FileOrder { by, turned: false }
            };
            this.model.update(cx, |m, cx| m.set_file_order(next, cx));
        });
        let width = match lang() {
            Lang::Ru => 110.,
            // As wide as the longest of them asks for.
            _ => 92. * longer(&[("Done", "Готово"), ("Priority", "Приоритет"), ("Left", "Осталось")]),
        };
        let select = self.select_with_popup(
            "ft-order",
            order.by.label(),
            true,
            false,
            width,
            Popup::FileOrder,
            choices,
            pick,
            window,
            p,
            cx,
        );
        let now = match (order.by, order.descending()) {
            (FileKey::Name, false) => L("From A to Z", "От А до Я"),
            (FileKey::Name, true) => L("From Z to A", "От Я до А"),
            (_, true) => L("The most first", "Сначала больше"),
            (_, false) => L("The least first", "Сначала меньше"),
        };
        let tip = Lf!("{now}. A click turns the order round.", "{now}. Щелчок переворачивает порядок.");
        let turned = FileOrder {
            turned: !order.turned,
            ..order
        };
        let way = icon_button(
            "ft-order-way",
            if order.descending() {
                glyph::DOWN
            } else {
                glyph::UP
            },
            true,
            &tip,
            p,
        )
        .debug_selector(|| "ft-order-way".into())
        .on_click(cx.listener(move |this, _, _, cx| {
            this.model.update(cx, |m, cx| m.set_file_order(turned, cx));
        }));
        div()
            .flex()
            .flex_shrink_0()
            .items_center()
            .gap(px(4.))
            .child(select)
            .child(way)
            .into_any_element()
    }

    /// `.dt-apply`: the bar under the tree while the ticks differ from the engine's.
    pub(in crate::views::details) fn render_files_apply(
        &self,
        t: &Torrent,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        if t.kind != Kind::Intake || !self.dirty {
            return None;
        }
        let sel = self.sel.as_ref()?;
        let tree = self.file_tree.as_ref()?;
        let size = tree.sums.as_ref()?.get(&tree.top.id)?.size;
        let n = count(
            sel.len() as u64,
            ["file", "files"],
            ["файл", "файла", "файлов"],
        );
        let s = bytes(size);
        let empty = sel.is_empty();
        let h = t.info_hash.clone();
        let mut apply = button(
            "dt-apply",
            Variant::Primary,
            false,
            None,
            L("Apply", "Применить"),
            empty,
            p,
        )
        .debug_selector(|| "dt-apply".into());
        if !empty {
            apply = apply.on_click(cx.listener(move |this, _, _, cx| {
                let (hash, h) = (h.clone(), h.clone());
                let pick: Vec<u32> = this.sel.iter().flatten().copied().collect();
                let task = this.call(
                    L(
                        "Couldn't change the file selection",
                        "Не удалось сменить выбор файлов",
                    ),
                    move |b| b.set_files(&h, pick),
                    cx,
                );
                cx.spawn(
                    async move |this: gpui_kit::WeakEntity<Self>, cx: &mut gpui_kit::AsyncApp| {
                        if task.await.is_some() {
                            let _ = this.update(cx, |this, cx| {
                                // Another torrent's ticks by now are not applied yet.
                                if this.hash.as_deref() == Some(hash.as_str()) {
                                    this.dirty = false;
                                    this.reload_files(cx);
                                }
                            });
                        }
                    },
                )
                .detach();
            }));
        }
        let discard = button(
            "dt-discard",
            Variant::Ghost,
            false,
            None,
            L("Discard", "Отменить"),
            false,
            p,
        )
        .on_click(cx.listener(|this, _, _, cx| {
            this.dirty = false;
            this.sel = this
                .files
                .as_ref()
                .map(|r| r.iter().filter(|f| f.included).map(|f| f.index).collect());
            this.files_changed(true);
            this.reload_files(cx);
            cx.notify();
        }));
        let selected = Lf!("{n} selected, {s}", "Выбрано {n}, {s}");
        let buttons = div().flex().gap(px(8.)).child(discard).child(apply);
        Some(
            div()
                .flex()
                .flex_wrap()
                .gap_x(px(24.))
                .gap_y(px(10.))
                .py(px(12.))
                .px(px(16.))
                .bg(p.surface)
                .border_t_1()
                .border_color(p.line)
                .text_size(crate::theme::fs(13.))
                .children(self.unticked_part(p, cx))
                .child(self.apply_part(selected, buttons, p))
                .into_any_element(),
        )
    }

    /// Words and their buttons in the bar with Apply. Two such parts stand side by side, or one
    /// under the other where there is no room; in a narrow panel the buttons go under the words.
    pub(in crate::views::details) fn apply_part(&self, words: String, buttons: Div, p: &Palette) -> Div {
        let w = self.room.map_or(300., |r| (r - 32.).min(300.));
        div()
            .flex_1()
            .min_w(px(w))
            .flex()
            .flex_wrap()
            .items_center()
            .gap(px(8.))
            .child(div().flex_1().min_w(px(110. * scale())).text_color(p.text_2).child(words))
            .child(buttons.flex_shrink_0())
    }
}
