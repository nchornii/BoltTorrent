//! A line of the files: a folder or a file, on one line or on two, and its buttons.

use super::*;
use crate::theme::Words as _;

/// How much of a file is here (None: the engine did not say, or the file is empty).
pub(super) fn file_share(f: Option<&FileRow>) -> Option<f64> {
    f.filter(|f| f.length > 0)
        .map(|f| f.have_bytes as f64 / f.length as f64)
}

/// The user's text size against the design's.
pub(super) fn scale() -> f32 {
    super::super::panel::text_scale()
}

/// Whether a compact line shows its controls: under the pointer, or while its priority's
/// choices are open or on their way out (they hang under its select).
pub(super) fn file_line_hot(hovered: bool, popup: Option<Popup>, gone: Option<Popup>, idx: u32) -> bool {
    hovered || popup == Some(Popup::Priority(idx)) || gone == Some(Popup::Priority(idx))
}

impl DetailsView {
    /// The body of a file's line. Beside the name, and on all of a line that has no tick (Air), a
    /// click with Ctrl or Shift picks the line (issue #42), as one on the name does.
    fn file_line(&self, idx: u32, cx: &mut Context<Self>) -> gpui_kit::Stateful<Div> {
        div().id(SharedString::from(format!("ft-f-{idx}"))).on_click(cx.listener(
            move |this, e: &ClickEvent, _, cx| {
                let keys = e.modifiers();
                this.file_clicked(idx, keys.secondary(cx), keys.shift, cx);
            },
        ))
    }

    /// A click on a file's name: it ticks the file, or with Ctrl or Shift picks its line.
    fn click_file(&mut self, idx: u32, on: bool, e: &ClickEvent, cx: &mut Context<Self>) {
        let keys = e.modifiers();
        // Not the line's click as well.
        cx.stop_propagation();
        if !self.file_clicked(idx, keys.secondary(cx), keys.shift, cx) {
            self.set_ticks(&[idx], on, cx);
        }
    }

    pub(super) fn folder_row(
        &self,
        node: &Node,
        depth: usize,
        tc: &TreeCtx,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = tc.p;
        let open = self.dir_open(node, depth);
        let sums = tc
            .tree
            .sums
            .as_ref()
            .and_then(|s| s.get(&node.id))
            .copied()
            .unwrap_or_default();
        let Ticked {
            files,
            on,
            size,
            have,
            left,
            ..
        } = sums;
        let all_on = on == files;
        let some_on = on > 0;
        let (id, id_tick) = (node.id.clone(), node.id.clone());
        let hover = p.raise;
        let tw_hover = p.raise_2;

        let folder_path = node.path();
        let menu =
            self.folder_menu_listener(node.id.clone(), folder_path.clone(), &tc.folder, cx);
        let renaming = folder_path
            .as_ref()
            .filter(|_| tc.editable)
            .and_then(|path| self.rename_field(path, window, p, cx));
        // Tablo: the folder's pencil and copy come on hover.
        let key = format!("d{}", node.id);
        let hot = !tc.compact || self.line_hot(&key, window, cx);
        let own_path = folder_path.clone();
        let folder_path = folder_path.filter(|_| hot);
        let in_two = |b: AnyElement| if tc.two_lines { overhang(b) } else { b };
        let copy = folder_path.as_ref().filter(|_| renaming.is_none()).map(|path| {
            in_two(self.copy_path_button(
                format!("ft-cp-{}", node.id),
                super::super::copy_path::disk_path(&tc.folder, path),
                p,
                cx,
            ))
        });
        let pencil = folder_path
            .filter(|_| tc.editable && renaming.is_none())
            .map(|path| in_two(self.rename_button(format!("ft-ren-{}", node.id), path, true, p, cx)));
        let twisty = div()
            .id(SharedString::from(format!("ft-tw-{}", node.id)))
            .size(px(if tc.compact { 20. } else { 24. }))
            .when(!tc.compact, |d| d.ml(px(-4.)))
            .flex_shrink_0()
            .rounded(crate::theme::r(4.))
            .middle()
            .text_color(p.text_3)
            .cursor_pointer()
            .key_stop()
            .hover(move |s| s.bg(tw_hover))
            .child(icon(
                if open {
                    glyph::CHEVRON_DOWN
                } else {
                    glyph::CHEVRON_RIGHT
                },
                12.,
            ))
            .tooltip(ui::tip(if open {
                L("Collapse", "Свернуть")
            } else {
                L("Expand", "Развернуть")
            }))
            .on_click(cx.listener(move |this, _, _, cx| {
                // Not the folder's tick (Tablo puts the twisty inside the ticking label).
                cx.stop_propagation();
                this.open_dirs.insert(id.clone(), !open);
                cx.notify();
            }));
        // Tablo: tick, twisty, folder, name, so the ticks of a level stand in one column and
        // a folder's files step in under it; Classic: twisty, tick, folder, name.
        let mut name = div().row(4.).min_w_0();
        let mut twisty = Some(twisty);
        if tc.compact {
            name = name.children(twisty.take());
        }
        let name = name
            .child(
                crate::theme::svg_icon(if open { "folder-open" } else { "folder" }, 16., p.text_3)
                    .mr(px(2.)),
            )
            .child(
                div()
                    .debug_selector({
                        let id = node.id.clone();
                        move || format!("ft-dname-{id}")
                    })
                    .min_w_0()
                    .truncate()
                    .child(node.name.clone()),
            )
            .children(pencil)
            .children(copy);
        let tick_gap = if tc.compact { 8. } else { 10. };
        let label: AnyElement = if let Some(field) = renaming {
            div()
                .rest()
                .flex()
                .items_center()
                .gap(px(tick_gap))
                .child(check_box(all_on, some_on, p))
                .child(field)
                .into_any_element()
        } else if tc.editable {
            div()
                .id(SharedString::from(format!("ft-chk-{}", node.id)))
                .when_some(own_path, |d, path| d.on_action(Self::rename_listener(path, cx)))
                .rest()
                .flex()
                .items_center()
                .gap(px(tick_gap))
                .cursor_pointer()
                .key_stop()
                .child(check_box(all_on, some_on, p))
                .child(name)
                .on_click(cx.listener(move |this, _, _, cx| {
                    this.set_ticks(&this.files_in(&id_tick), !all_on, cx)
                }))
                .into_any_element()
        } else {
            name.flex_1().into_any_element()
        };
        let share = (size > 0).then(|| have as f64 / size as f64);
        // Issue #9: while the check has not told of all its files, where it is with them.
        let progress = sums.progress(some_on || !tc.editable);
        let in_check = matches!(progress, Progress::Waiting | Progress::Checking(_));
        let check_tip = match progress {
            Progress::Waiting => Some(L(
                "Waiting: the check of the files has not come to all of them yet",
                "Ждёт: проверка файлов ещё не дошла до всех его файлов",
            )),
            Progress::Checking(_) => Some(L(
                "The check of the files reads them now",
                "Проверка файлов читает их сейчас",
            )),
            _ => None,
        };
        if tc.compact && tc.two_lines {
            // As a file's line of two: the name's line, then under the name its size and how
            // far it is. The twisty is in the name's line, before the folder's icon.
            let id = node.id.clone();
            return div()
                .id(SharedString::from(format!("ft-d-{}", node.id)))
                .debug_selector(move || format!("ft-dline-{id}"))
                .col()
                .gap(px(2.))
                .py(px(6.))
                .pr(px(16.))
                .pl(px(16. + depth as f32 * 18.))
                .border_b_1()
                .border_color(p.line)
                .font_weight(FontWeight::SEMIBOLD)
                .hover(move |s| s.bg(hover))
                .on_mouse_down(MouseButton::Right, menu)
                .on_hover(self.hover_listener(key.clone(), cx))
                .on_key_up(self.tab_listener(key.clone(), cx))
                .child(div().flex().items_center().min_h(px(20.)).child(label))
                .child(
                    div()
                        .row(8.)
                        .min_h(px(18.))
                        // Under the name: past the tick, the twisty and the folder's icon.
                        .pl(px(
                            if tc.editable { crate::theme::CHECK_BOX + 8. } else { 0. }
                                + 20. + 4. + 16. + 2. + 4.,
                        ))
                        .child(size_cell(bytes(size), p).ml(px(0.)))
                        .child(div().flex_1())
                        .child(progress_cell(
                            format!("ft-dp-{}", node.id),
                            progress,
                            check_tip.map(str::to_owned),
                            p,
                        )),
                )
                .into_any_element();
        }
        let row = div()
            .id(SharedString::from(format!("ft-d-{}", node.id)))
            .row(8.)
            .pr(px(12.))
            .font_weight(FontWeight::SEMIBOLD)
            .hover(move |s| s.bg(hover))
            .on_mouse_down(MouseButton::Right, menu)
            .map(|d| {
                if tc.compact {
                    d.min_h(px(32.))
                        .py(px(2.))
                        .pr(px(16.))
                        .pl(px(16. + depth as f32 * 18.))
                        .border_b_1()
                        .border_color(p.line)
                        .on_hover(self.hover_listener(key.clone(), cx))
                        .on_key_up(self.tab_listener(key.clone(), cx))
                } else {
                    d.min_h(px(30.)).py(px(3.)).pl(px(depth as f32 * 18.))
                }
            })
            .children(twisty)
            .child(label);
        if tc.compact {
            row.child(size_cell(bytes(size), p).min_w(px(56. * scale())))
                .child(progress_cell(
                    format!("ft-dp-{}", node.id),
                    progress,
                    check_tip.map(str::to_owned),
                    p,
                ))
                .into_any_element()
        } else {
            // The cells of a file's line, so the header's columns stand over the folder's sums
            // too: how far, the actions' place (empty), the size and what is left.
            let id = format!("ft-dp-{}", node.id);
            let bar = if in_check {
                Some(classic_cell(id, progress, p).tooltip(ui::tip(check_tip.unwrap_or_default())))
            } else {
                share.filter(|_| some_on || !tc.editable).map(|s| {
                    div()
                        .id(SharedString::from(id))
                        .flex_shrink_0()
                        .w(px(done_w()))
                        .py(px(4.))
                        .child(
                            crate::views::tablo::meters::meter(
                                s as f32,
                                4.,
                                if s >= 1. { p.k } else { p.text },
                                p.piece_miss,
                            )
                            .w_full(),
                        )
                        .tooltip(ui::tip(percent(s)))
                })
            };
            row.children(bar)
                .when(tc.act_w > 0., |d| d.child(div().flex_shrink_0().w(px(tc.act_w))))
                .child(size_cell(bytes(size), p).w(px(size_w())))
                .when(tc.editable, |d| {
                    let left = if some_on && !sums.unknown_yet() {
                        bytes(left)
                    } else {
                        "—".to_owned()
                    };
                    d.child(size_cell(left, p).w(px(size_w())))
                })
                .into_any_element()
        }
    }

    pub(super) fn file_row(
        &self,
        f: &TreeFile,
        depth: usize,
        tc: &TreeCtx,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        if tc.compact {
            return self.file_row_compact(f, depth, tc, window, cx);
        }
        let p = tc.p;
        let name = f.path.last().cloned().unwrap_or_default();
        let on = tc.sel.contains(&f.index);
        let share = file_share(tc.row(f.index));
        let hover = p.raise;
        let idx = f.index;
        // Issue #9: where the check of the files is with this one.
        let check = tc.row(idx).and_then(|r| r.check.map(|c| (r, c)));
        let reading = matches!(check, Some((_, FileCheck::Reading { .. })));
        let width = crate::chrome::room(window).width.as_f32() / scale();
        // In a window this small the name of the file being read needs the place of its pencil and
        // copy (the menu of the line has both), and in the smallest that of its mark too: the amber
        // bar says the same.
        let (small, smallest) = (width < 1100., width < 860.);
        // The file's own path (a filtered list shows it flattened).
        let real = tc
            .row(idx)
            .map_or_else(|| f.path.clone(), |r| r.path.clone());
        let renaming = tc
            .editable
            .then(|| self.rename_field(&real, window, p, cx))
            .flatten();
        let label: AnyElement = if let Some(field) = renaming {
            div()
                .rest()
                .row(10.)
                .child(check_box(on, false, p))
                .child(field)
                .into_any_element()
        } else if tc.editable {
            let pencil =
                self.rename_button(format!("ft-ren-f{idx}"), real.clone(), false, p, cx);
            let copy = self.copy_path_button(
                format!("ft-cp-f{idx}"),
                tc.disk_path(idx, &real),
                p,
                cx,
            );
            div()
                .id(SharedString::from(format!("ft-chk-f{idx}")))
                .on_action(Self::rename_listener(real.clone(), cx))
                .rest()
                .row(10.)
                .cursor_pointer()
                .key_stop()
                .child(check_box(on, false, p))
                .child(
                    div()
                        .min_w_0()
                        .row(6.)
                        .child(crate::theme::svg_icon(file_svg(&name), 12., p.text_3))
                        .child(
                            div()
                                .min_w_0()
                                .truncate()
                                .text_color(if on { p.text } else { p.text_3 })
                                .child(name.clone()),
                        )
                        .children((reading && !smallest).then(|| checking_tag(idx, p)))
                        .when(!(reading && small), |d| d.child(pencil).child(copy)),
                )
                .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                    this.click_file(idx, !on, e, cx)
                }))
                .into_any_element()
        } else {
            div()
                .rest()
                .row(6.)
                .child(crate::theme::svg_icon(file_svg(&name), 12., p.text_3))
                .child(div().min_w_0().truncate().child(name.clone()))
                .children(reading.then(|| checking_tag(idx, p)))
                .child(self.copy_path_button(
                    format!("ft-cp-f{idx}"),
                    tc.disk_path(idx, &real),
                    p,
                    cx,
                ))
                .into_any_element()
        };
        let bar = match check.filter(|_| on || !tc.editable || tc.chosen_check) {
            Some((r, c)) => Some(check_cell(idx, c, r, p)),
            // What a check of this very file found (issue #42).
            None if let Some(r) = tc.row(idx).filter(|r| r.found.is_some()) => Some(
                classic_cell(format!("ft-p-{idx}"), file_progress(Some(r), on), p)
                    .debug_selector(move || format!("ft-found-{idx}"))
                    .tooltip(ui::tip(found_hint(r).unwrap_or_default())),
            ),
            None if !on && tc.row(idx).is_some_and(|r| r.deleted) => Some(
                classic_cell(format!("ft-p-{idx}"), Progress::Deleted, p)
                    .debug_selector(move || format!("ft-gone-{idx}"))
                    .tooltip(ui::tip(deleted_words())),
            ),
            None => share.filter(|_| on).map(|s| {
                div()
                    .id(SharedString::from(format!("ft-p-{idx}")))
                    .flex_shrink_0()
                    .w(px(done_w()))
                    .py(px(4.))
                    .child(
                        crate::views::tablo::meters::meter(
                            s as f32,
                            4.,
                            if s >= 1. { p.k } else { p.text },
                            p.piece_miss,
                        )
                        .w_full(),
                    )
                    .tooltip(ui::tip(percent(s)))
            }),
        };
        let act = self.file_actions(f, &name, on, tc, window, cx);
        // What is left to download of it (the header's «Left»); nothing for what is unticked,
        // nor for what the check has not read yet.
        let left = match tc.row(idx) {
            Some(r) if on && !unknown_yet(r.check) => bytes(r.length.saturating_sub(r.have_bytes)),
            _ => "—".to_owned(),
        };
        let row = picked_line(self.file_line(idx, cx), self.extra.picked.has(idx), p)
            .py(px(3.))
            .pr(px(12.))
            .pl(px(depth as f32 * 18. + 24.))
            .min_h(px(30.))
            .debug_selector(move || format!("ft-line-{idx}"))
            .hover(move |s| s.bg(hover))
            .on_mouse_down(
                MouseButton::Right,
                self.file_menu_listener(idx, real.clone(), tc.disk_path(idx, &real), cx),
            );
        row.row(8.)
            .child(label)
            .children(bar)
            .when(tc.act_w > 0., |d| {
                d.child(
                    div()
                        .flex_shrink_0()
                        .w(px(tc.act_w))
                        .flex()
                        .justify_end()
                        .children(act),
                )
            })
            .child(size_cell(bytes(f.length), p).w(px(size_w())))
            .when(tc.editable, |d| d.child(size_cell(left, p).w(px(size_w()))))
            .into_any_element()
    }

    /// Tablo's line of a file (round 13): tick, name, size and how far it is. Under the
    /// pointer (or while its priority's choices are open) the end of the line turns into the
    /// priority and Play, and the pencil and copy follow the name.
    fn file_row_compact(
        &self,
        f: &TreeFile,
        depth: usize,
        tc: &TreeCtx,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = tc.p;
        let name = f.path.last().cloned().unwrap_or_default();
        let on = tc.sel.contains(&f.index);
        let idx = f.index;
        let key = format!("f{idx}");
        let hot = file_line_hot(
            self.line_hot(&key, window, cx),
            self.popup,
            self.popup_gone.get(),
            idx,
        );
        let hover = p.raise;
        // The file's own path (a filtered list shows it flattened).
        let real = tc
            .row(idx)
            .map_or_else(|| f.path.clone(), |r| r.path.clone());
        let renaming = tc
            .editable
            .then(|| self.rename_field(&real, window, p, cx))
            .flatten();
        // The pencil and copy follow the name; in a narrow download's line of one, where the
        // priority stands too, they take the size's place, so the name is not cut under the
        // pointer (the size is in its tooltip).
        let at_end = tc.narrow && tc.editable && !tc.two_lines;
        let mut tools: Vec<AnyElement> = Vec::new();
        let label: AnyElement = if let Some(field) = renaming {
            div()
                .rest()
                .row(8.)
                .when(tc.editable, |d| d.child(check_box(on, false, p)))
                .child(field)
                .into_any_element()
        } else {
            tools = if hot {
                let mut v = Vec::new();
                if tc.editable {
                    v.push(self.rename_button(format!("ft-ren-f{idx}"), real.clone(), false, p, cx));
                }
                v.push(self.copy_path_button(
                    format!("ft-cp-f{idx}"),
                    tc.disk_path(idx, &real),
                    p,
                    cx,
                ));
                if tc.two_lines {
                    v = v.into_iter().map(overhang).collect();
                }
                v
            } else {
                Vec::new()
            };
            let words = div()
                .min_w_0()
                .row(4.)
                .child(
                    div()
                        .id(SharedString::from(format!("ft-n-{idx}")))
                        .debug_selector(move || format!("ft-name-{idx}"))
                        .min_w_0()
                        .truncate()
                        .text_color(if on || !tc.editable { p.text } else { p.text_3 })
                        .child(name.clone())
                        .tooltip(ui::tip(format!("{name} · {}", bytes(f.length)))),
                )
                .when(!at_end, |d| d.children(std::mem::take(&mut tools)));
            if tc.editable {
                div()
                    .id(SharedString::from(format!("ft-chk-f{idx}")))
                    .on_action(Self::rename_listener(real.clone(), cx))
                    .rest()
                    .row(8.)
                    .cursor_pointer()
                    .key_stop()
                    .child(check_box(on, false, p))
                    .child(words)
                    .on_click(cx.listener(move |this, e: &ClickEvent, _, cx| {
                        this.click_file(idx, !on, e, cx)
                    }))
                    .into_any_element()
            } else {
                words.flex_1().into_any_element()
            }
        };
        let high = tc
            .row(idx)
            .is_some_and(|r| r.priority == Priority::High)
            && tc.editable
            && on;
        let size = size_cell(bytes(f.length), p).min_w(px(56. * scale()));
        let row = picked_line(self.file_line(idx, cx), self.extra.picked.has(idx), p)
            .pr(px(16.))
            .pl(px(16. + depth as f32 * 18.))
            .border_b_1()
            .border_color(p.line)
            .debug_selector(move || format!("ft-line-{idx}"))
            .hover(move |s| s.bg(hover))
            .on_mouse_down(
                MouseButton::Right,
                self.file_menu_listener(idx, real.clone(), tc.disk_path(idx, &real), cx),
            )
            .on_hover(self.hover_listener(key.clone(), cx))
            .on_key_up(self.tab_listener(key, cx));
        let progress = file_progress(tc.row(idx), on || !tc.editable || tc.chosen_check);
        let tip = tc
            .row(idx)
            .and_then(|r| r.check.map(|c| check_words(c, r)).or_else(|| found_hint(r)));
        if tc.two_lines {
            // The name's line, then its size under the name and at the end how far it is (the
            // file the check reads: its mark and percent), or under the pointer its priority
            // and Play.
            let text_w = |s: &str, size: f32, weight| {
                crate::views::tablo::text_width(window, s, crate::theme::fs(size), weight)
            };
            let reading = match progress {
                Progress::Checking(read) if !hot => Some(read),
                _ => None,
            };
            // How wide the end is where it may not leave the size its room.
            let end_w = if hot {
                let has_prio = tc.editable && on && tc.row(idx).is_some();
                let media = on && bolttorrent_services::is_media(&name);
                Some(actions_width(has_prio, media, tc.play_slot))
            } else {
                reading.map(|read| {
                    let tag = text_w(L("checking", "проверяется"), 11., FontWeight::MEDIUM) + 10.;
                    let pct = read.map_or(0., |_| 8. + 38. * scale());
                    let mark = if high { 12. + 8. } else { 0. };
                    mark + tag + pct
                })
            };
            let free = tc.line_w
                - depth as f32 * 18.
                - if tc.editable { crate::theme::CHECK_BOX + 8. } else { 0. };
            // A large text in the narrowest panel: the size gives way (it is in the name's
            // tooltip, as in the reading file's line of one).
            let sized = end_w.is_none_or(|end| {
                text_w(&bytes(f.length), 12., FontWeight::NORMAL) + 4. + 8. + end <= free
            });
            let end: Vec<AnyElement> = if hot {
                let act = self.file_actions(f, &name, on, tc, window, cx);
                act.map(|a| {
                    overhang(
                        div()
                            .debug_selector(move || format!("ft-act-{idx}"))
                            .flex_shrink_0()
                            .child(a)
                            .into_any_element(),
                    )
                })
                .into_iter()
                .collect()
            } else {
                let mark = high.then(|| high_mark(idx, p).into_any_element());
                let cell = if let Some(read) = reading {
                    reading_cell(idx, read, tip, p).min_w(px(0.)).into_any_element()
                } else {
                    progress_cell(format!("ft-p-{idx}"), progress, tip, p).into_any_element()
                };
                mark.into_iter().chain([cell]).collect()
            };
            return row
                .col()
                .gap(px(2.))
                .py(px(6.))
                .child(div().flex().items_center().min_h(px(20.)).child(label))
                .child(
                    div()
                        .row(8.)
                        .min_h(px(18.))
                        .when(tc.editable, |d| d.pl(px(crate::theme::CHECK_BOX + 8.)))
                        .when(sized, |d| {
                            d.child(
                                size.ml(px(0.))
                                    .min_w(px(0.))
                                    .debug_selector(move || format!("ft-size-{idx}")),
                            )
                        })
                        .child(
                            div()
                                .ml_auto()
                                .row(8.)
                                .children(end),
                        ),
                )
                .into_any_element();
        }
        let row = row
            .row(8.)
            .min_h(px(32.))
            .py(px(2.))
            .child(label);
        let row = if hot {
            let act = self.file_actions(f, &name, on, tc, window, cx);
            row.children(act.map(|a| {
                div()
                    .debug_selector(move || format!("ft-act-{idx}"))
                    .flex_shrink_0()
                    .child(a)
            }))
            .map(|d| {
                if tools.is_empty() {
                    d.child(size)
                } else {
                    d.children(tools)
                }
            })
        } else {
            row.when(high, |d| d.child(high_mark(idx, p)))
            .map(|d| {
                if let Progress::Checking(read) = progress {
                    // Issue #9: the file the check reads now. Its mark and how much of it was
                    // read take the place of its size (in the name's tooltip) and bar, so its
                    // name keeps as much room as its neighbours' even in a narrow column.
                    d.child(reading_cell(idx, read, tip, p))
                } else {
                    d.child(size)
                        .child(progress_cell(format!("ft-p-{idx}"), progress, tip, p))
                }
            })
        };
        row.into_any_element()
    }

    /// Keeps which line of the file list the pointer is over (Tablo shows that line's
    /// controls).
    fn hover_listener(
        &self,
        key: String,
        cx: &mut Context<Self>,
    ) -> impl Fn(&bool, &mut Window, &mut gpui_kit::App) + 'static {
        cx.listener(move |this, on: &bool, _, cx| {
            if *on {
                if this.file_hover.as_deref() != Some(key.as_str()) {
                    this.file_hover = Some(key.clone());
                    cx.notify();
                }
            } else if this.file_hover.as_deref() == Some(key.as_str()) {
                this.file_hover = None;
                cx.notify();
            }
        })
    }

    /// Whether a compact line shows its controls: the pointer is over it, or the keyboard's
    /// focus is in it.
    fn line_hot(&self, key: &str, window: &Window, cx: &gpui_kit::App) -> bool {
        self.file_hover.as_deref() == Some(key)
            || (self.file_key.as_deref() == Some(key)
                && window.last_input_was_keyboard()
                && self.focus.contains_focused(window, cx))
    }

    /// Tab brought the focus into a line: its controls come, and the next Tab goes on to them.
    fn tab_listener(
        &self,
        key: String,
        cx: &mut Context<Self>,
    ) -> impl Fn(&gpui_kit::KeyUpEvent, &mut Window, &mut gpui_kit::App) + 'static {
        cx.listener(move |this, e: &gpui_kit::KeyUpEvent, _, cx| {
            if e.keystroke.key == "tab" && this.file_key.as_deref() != Some(key.as_str()) {
                this.file_key = Some(key.clone());
                cx.notify();
            }
        })
    }

    /// F2 with the focus on a file's or a folder's line renames it, not the torrent.
    fn rename_listener(
        path: Vec<String>,
        cx: &mut Context<Self>,
    ) -> impl Fn(&RenameTorrent, &mut Window, &mut gpui_kit::App) + 'static {
        cx.listener(move |this, _: &RenameTorrent, window, cx| {
            this.start_rename(path.clone(), window, cx)
        })
    }

    /// `.ft-act`: the priority (Intake, ticked files) and Play for media files.
    fn file_actions(
        &self,
        f: &TreeFile,
        name: &str,
        on: bool,
        tc: &TreeCtx,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<AnyElement> {
        let p = tc.p;
        let media = on && bolttorrent_services::is_media(name);
        let row = tc.row(f.index);
        let prio = (tc.editable && on).then_some(()).and(row).map(|r| {
            let hi = r.priority == Priority::High;
            let idx = f.index;
            let pick: OnPick = Rc::new(move |this: &mut Self, i: usize, cx: &mut Context<Self>| {
                let Some(h) = this.hash.clone() else { return };
                let to = if i == 1 {
                    Priority::High
                } else {
                    Priority::Normal
                };
                let task = this.call(
                    L(
                        "Couldn't change the priority",
                        "Не удалось сменить приоритет",
                    ),
                    move |b| b.set_file_priority(&h, vec![idx], to),
                    cx,
                );
                cx.spawn(
                    async move |this: gpui_kit::WeakEntity<Self>, cx: &mut gpui_kit::AsyncApp| {
                        task.await;
                        let _ = this.update(cx, |this, cx| this.reload_files(cx));
                    },
                )
                .detach();
            });
            let width = prio_width();
            self.select_with_popup(
                &format!("ft-prio-{idx}"),
                if hi {
                    L("High", "Высокий")
                } else {
                    L("Normal", "Обычный")
                },
                true,
                hi,
                width,
                Popup::Priority(idx),
                vec![
                    (L("Normal", "Обычный").to_owned(), !hi),
                    (L("High", "Высокий").to_owned(), hi),
                ],
                pick,
                window,
                p,
                cx,
            )
        });
        if !media && prio.is_none() {
            return None;
        }
        let has_prio = prio.is_some();
        let mut act: Div = div().flex().items_center().flex_shrink_0();
        if has_prio {
            act = act.gap(px(6.));
        }
        if let Some(prio) = prio {
            act = act.child(prio);
        }
        if has_prio && !media && tc.play_slot {
            // Play's place, empty (the 26 px button).
            act = act.child(div().w(px(26.)).flex_shrink_0());
        }
        if media {
            let h = tc.hash.clone();
            let idx = f.index;
            let tip = Lf!("Play “{name}”", "Смотреть «{name}»");
            act = act.child(
                icon_button(
                    SharedString::from(format!("ft-play-{idx}")),
                    glyph::PLAYER,
                    true,
                    &tip,
                    p,
                )
                .on_click(cx.listener(move |this, _, _, cx| {
                    let h = h.clone();
                    this.fire(
                        L("Couldn't open the player", "Не удалось открыть плеер"),
                        move |b| b.open_in_player(&h, Some(idx)),
                        cx,
                    );
                })),
            );
        }
        Some(act.into_any_element())
    }
}
