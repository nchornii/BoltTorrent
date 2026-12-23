//! The text boxes and lists of the details: filled from the torrent, saved when they are left.

use super::*;

impl DetailsView {
    pub(super) fn ensure_inputs(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.inputs.is_some() {
            return;
        }
        let mut make = |cx: &mut Context<Self>| {
            let s = cx.new(|cx| InputState::new(window, cx));
            self.subs
                .push(cx.subscribe(&s, |_, _, ev: &InputEvent, cx| {
                    if matches!(ev, InputEvent::Change) {
                        cx.notify();
                    }
                }));
            s
        };
        let name = make(cx);
        let tags = make(cx);
        let up = make(cx);
        let down = make(cx);
        let peers = make(cx);
        let seed_time = make(cx);
        let ratio = make(cx);
        let idle = make(cx);
        let files_q = make(cx);
        files_q.update(cx, |s, cx| {
            s.set_placeholder(L("Find a file", "Найти файл"), window, cx)
        });
        // A box of Options saves on Enter and when it is left (`options.rs`).
        for (s, f) in [
            (&name, options::Field::Name),
            (&tags, options::Field::Tags),
            (&up, options::Field::Up),
            (&down, options::Field::Down),
            (&peers, options::Field::Peers),
        ] {
            self.subs.push(cx.subscribe_in(
                s,
                window,
                move |this, _, ev: &InputEvent, window, cx| match ev {
                    InputEvent::PressEnter { .. } => {
                        if let Some(t) = this.boxes_torrent(cx) {
                            this.save_box(&t, f, cx);
                        }
                    }
                    InputEvent::Blur => this.left_box(f, window, cx),
                    _ => {}
                },
            ));
        }
        // An own share limit applies the same way.
        for (s, which) in [
            (&ratio, share::Which::Ratio),
            (&seed_time, share::Which::Time),
            (&idle, share::Which::Idle),
        ] {
            self.subs.push(cx.subscribe_in(
                s,
                window,
                move |this, _, ev: &InputEvent, window, cx| match ev {
                    InputEvent::PressEnter { .. } => {
                        if let Some(t) = this.boxes_torrent(cx) {
                            this.apply_own_limit(&t, which, cx);
                        }
                    }
                    InputEvent::Blur => this.left_own_limit(which, window, cx),
                    _ => {}
                },
            ));
        }
        let trackers = cx.new(|cx| {
            TextareaState::new(window, cx).placeholder("udp://tracker.example.org:1337/announce")
        });
        self.subs
            .push(cx.subscribe(&trackers, |_, _, ev: &InputEvent, cx| {
                if matches!(ev, InputEvent::Change) {
                    cx.notify();
                }
            }));
        self.inputs = Some(Inputs {
            name,
            tags,
            up,
            down,
            peers,
            seed_time,
            ratio,
            idle,
            trackers,
            files_q,
        });
    }

    /// Esc in one of the panel's text boxes: the file filter empties first; otherwise the box
    /// lets the focus go to the panel (the next Esc closes). A box of Options goes back to what
    /// it had, the others keep what was typed. False
    /// when no box of the panel has the focus.
    pub(super) fn esc_in_field(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some(i) = &self.inputs else {
            return false;
        };
        if i.files_q.focus_handle(cx).is_focused(window) && !i.files_q.read(cx).value().is_empty()
        {
            let q = i.files_q.clone();
            q.update(cx, |s, cx| s.set_value(String::new(), window, cx));
            cx.notify();
            return true;
        }
        // A box of Options goes back to what is there: it would save on being left.
        let was = [
            (&i.name, &self.filled.name),
            (&i.tags, &self.filled.tags),
            (&i.up, &self.filled.up),
            (&i.down, &self.filled.down),
            (&i.peers, &self.filled.peers),
        ];
        for (s, was) in was {
            if s.focus_handle(cx).is_focused(window) {
                s.clone().update(cx, |s, cx| s.set_value(was.clone(), window, cx));
            }
        }
        let boxes = [
            i.name.focus_handle(cx),
            i.tags.focus_handle(cx),
            i.up.focus_handle(cx),
            i.down.focus_handle(cx),
            i.peers.focus_handle(cx),
            i.seed_time.focus_handle(cx),
            i.ratio.focus_handle(cx),
            i.idle.focus_handle(cx),
            i.files_q.focus_handle(cx),
            i.trackers.focus_handle(cx),
        ];
        if boxes.iter().any(|f| f.is_focused(window)) || self.source_box_focused(window, cx) {
            self.skip_blur = self.own_limit_focused(window, cx);
            window.focus(&self.focus, cx);
            cx.notify();
            return true;
        }
        false
    }

    /// Fills the boxes from the torrent when another one opens, and the boxes nobody touched
    /// when this one changes elsewhere (the edit window, a rule, the Web UI); the placeholders
    /// follow the language.
    pub(super) fn fill_inputs(&mut self, t: &Torrent, window: &mut Window, cx: &mut Context<Self>) {
        self.ensure_inputs(window, cx);
        let want = (t.info_hash.clone(), lang());
        let now = options::Filled::of(t);
        let same_for = self.inputs_for.as_ref() == Some(&want);
        if same_for && self.filled == now {
            return;
        }
        let new_torrent = self.inputs_for.as_ref().map(|x| &x.0) != Some(&t.info_hash);
        self.inputs_for = Some(want);
        let was = std::mem::replace(&mut self.filled, now.clone());
        let Some(i) = &self.inputs else { return };
        let no_limit = Lc("in an empty narrow box: no limit", "none", "нет").to_owned();
        type Same = fn(&str, &str) -> bool;
        let fields: [(&Entity<InputState>, String, String, Same, String); 8] = [
            (
                &i.name,
                was.name,
                now.name,
                options::same_text,
                t.original_name.clone(),
            ),
            (
                &i.tags,
                was.tags,
                now.tags,
                options::same_tags,
                L("e.g. linux, iso", "например, linux, iso").to_owned(),
            ),
            (&i.up, was.up, now.up, options::same_num, no_limit.clone()),
            (&i.down, was.down, now.down, options::same_num, no_limit.clone()),
            (&i.peers, was.peers, now.peers, options::same_num, no_limit),
            (
                &i.seed_time,
                was.seed_time,
                now.seed_time,
                options::same_num,
                "∞".into(),
            ),
            (
                &i.ratio,
                was.ratio,
                now.ratio,
                share::same_ratio,
                "2.0".into(),
            ),
            (&i.idle, was.idle, now.idle, options::same_num, "60".into()),
        ];
        for (s, was, now, same, placeholder) in fields {
            s.update(cx, |s, cx| {
                let untouched = was != now && {
                    let v = s.value();
                    same(&v, &was) || same(&v, &now)
                };
                if new_torrent || untouched {
                    s.set_value(now, window, cx);
                }
                if !same_for {
                    s.set_placeholder(placeholder, window, cx);
                }
            });
        }
    }

    /// F2 asked for this torrent's name (`AppModel::rename_torrent`): its box takes the focus
    /// with everything in it selected, so typing replaces the name and Enter saves it.
    ///
    /// The box of the download limit does so when «Изменить» of «Почему медленно?» led here.
    pub(super) fn take_rename(&mut self, t: &Torrent, window: &mut Window, cx: &mut Context<Self>) {
        if std::mem::take(&mut self.why.to_limit)
            && let Some(i) = &self.inputs
        {
            i.down.clone().update(cx, |s, cx| {
                s.focus(window, cx);
                s.select_all(window, cx);
            });
        }
        if self.model.read(cx).rename_wanted.as_deref() != Some(t.info_hash.as_str()) {
            return;
        }
        self.model.update(cx, |m, _| m.rename_wanted = None);
        let Some(i) = &self.inputs else { return };
        let name = i.name.clone();
        name.update(cx, |s, cx| {
            // The box is empty while the torrent goes by its own name: that name is what is
            // being changed, so it stands there to be edited.
            if s.value().is_empty() {
                s.set_value(t.name.clone(), window, cx);
            }
            s.focus(window, cx);
            s.select_all(window, cx);
        });
    }

    /// A select and, while open, its choices under it over everything, with a clear layer
    /// around them that closes them on a click outside.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn select_with_popup(
        &self,
        id: &str,
        label: &str,
        small: bool,
        hi: bool,
        width: f32,
        which: Popup,
        choices: Vec<(String, bool)>,
        on_pick: OnPick,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let h = if small { 24. } else { 30. };
        let trigger = ui::select_box(SharedString::from(id.to_owned()), label, small, hi, self.popup == Some(which), p)
            .debug_selector(|| id.to_owned())
            .w(px(width));
        self.with_choices(id, trigger, (width, h + 2., small), which, choices, on_pick, window, p, cx)
            .w(px(width))
            .into_any_element()
    }

    /// `trigger` with the choices of `which` dropping in under it: a card at least `width` wide,
    /// `top` under the trigger's own top.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn with_choices(
        &self,
        id: &str,
        trigger: Stateful<Div>,
        (width, top, small): (f32, f32, bool),
        which: Popup,
        choices: Vec<(String, bool)>,
        on_pick: OnPick,
        window: &mut Window,
        p: &Palette,
        cx: &mut Context<Self>,
    ) -> Div {
        let open = self.popup == Some(which);
        let gone = self.popup_gone.get() == Some(which);
        // The choices drop in under the box and leave the same way; only the select that is
        // open or on its way out keeps a presence (a file list has a select per row).
        let v = if open || gone {
            anim::pop(window, cx, SharedString::from(format!("{id}-pop-v")), open)
        } else {
            None
        };
        if gone && v.is_none() {
            self.popup_gone.set(None);
        }
        let mut wrap = div().relative().flex_shrink_0().child(
            trigger.on_click(cx.listener(move |this, _, _, cx| {
                if this.popup == Some(which) {
                    this.close_select();
                } else {
                    this.close_select();
                    if this.popup_gone.get() == Some(which) {
                        this.popup_gone.set(None);
                    }
                    this.popup = Some(which);
                }
                cx.notify();
            })),
        );
        if open {
            let vp = window.viewport_size();
            wrap = wrap.child(
                deferred(
                    anchored().position(point(px(0.), px(0.))).child(
                        div()
                            .id(SharedString::from(format!("{id}-smoke")))
                            .occlude()
                            .w(vp.width)
                            .h(vp.height)
                            .on_mouse_down(
                                MouseButton::Left,
                                cx.listener(|this, _, _, cx| {
                                    this.close_select();
                                    cx.notify();
                                }),
                            ),
                    ),
                )
                .with_priority(2),
            );
        }
        if let Some(v) = v {
            let mut card = ui::popup_card(
                SharedString::from(format!("{id}-pop{}", if open { "" } else { "-gone" })),
                width,
                open,
                p,
            );
            for (i, (label, on)) in choices.into_iter().enumerate() {
                let pick = on_pick.clone();
                let item = ui::popup_item(
                    SharedString::from(format!("{id}-pop-{i}")),
                    &label,
                    on,
                    open,
                    p,
                )
                .debug_selector(|| format!("{id}-pop-{i}"))
                .text_size(theme::fs(if small { 12. } else { 13. }));
                card = card.child(if open {
                    item.on_click(cx.listener(move |this, _, _, cx| {
                        this.close_select();
                        pick(this, i, cx);
                        cx.notify();
                    }))
                } else {
                    item
                });
            }
            wrap = wrap.child(
                div().absolute().top(px(top)).left_0().child(
                    deferred(
                        anchored()
                            .snap_to_window_with_margin(px(4.))
                            .child(anim::popped(card, v, false)),
                    )
                    .with_priority(3),
                ),
            );
        }
        wrap
    }

    /// Asks where to save the .torrent and copies it there.
    pub(super) fn save_torrent(&self, hash: String, folder: &str, name: &str, cx: &mut Context<Self>) {
        crate::views::dialogs::save_torrent_dialog(
            self.model.clone(),
            hash,
            name,
            crate::views::dialogs::save_dir(folder),
            false,
            cx,
        );
    }
}
