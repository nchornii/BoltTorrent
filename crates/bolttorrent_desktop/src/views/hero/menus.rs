//! The menus of the tiles, and the row as the user arranges it: a tile dragged to another place.

use super::*;
use crate::theme::Words as _;

/// A tile being dragged to another place in the row.
#[derive(Clone, Copy)]
pub(super) struct TileMove(pub(super) Tile);

/// What the computer does once the queue is done, as the queue tile says it: «Потом: сон».
pub(super) fn after_label(v: AfterDone) -> &'static str {
    match v {
        AfterDone::Nothing => L("Then: nothing", "Потом: ничего"),
        AfterDone::Sleep => L("Then: sleep", "Потом: сон"),
        AfterDone::Shutdown => L("Then: shut down", "Потом: выключение"),
        AfterDone::Quit => L("Then: quit", "Потом: выход"),
    }
}

/// The same in the tile's menu, which has room to say whom quitting closes.
fn after_menu_label(v: AfterDone) -> &'static str {
    match v {
        AfterDone::Nothing => L("Do nothing", "Ничего не делать"),
        AfterDone::Sleep => L("Sleep", "Перевести в сон"),
        AfterDone::Shutdown => L("Shut down", "Выключить компьютер"),
        AfterDone::Quit => L("Quit BoltTorrent", "Выйти из BoltTorrent"),
    }
}

/// The one list's switch in the speed tile while Air is on: the tiles speak of everything,
/// downloads first, or of Air alone. The list keeps showing both.
pub(super) fn kind_switch(mode: Kind, p: &Palette, cx: &Context<HeroView>) -> Div {
    // Arrows only: the tile's title says which side is shown, the hint says it in words.
    let item = |k: Kind, glyph: &'static str, hint: &'static str| {
        let on = mode == k;
        let (hover, press) = (p.text_2, p.raise_3);
        div()
            .id(SharedString::from(format!("hero-kind-{k:?}")))
            .occlude()
            .middle()
            .size(px(24.))
            .rounded(theme::r(6.))
            .text_color(if on { p.text } else { p.text_3 })
            .when(on, |d| d.bg(p.raise_2))
            .when(!on, |d| {
                d.cursor_pointer().key_stop()
                    .hover(move |s| s.text_color(hover))
                    .active(move |s| s.bg(press))
            })
            .child(theme::svg_icon_inherit_as(glyph, 16., on))
            .tooltip(tip(hint))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.model.update(cx, |m, cx| m.set_mode(k, cx));
            }))
    };
    div()
        .row(2.)
        .p(px(2.))
        .rounded(theme::r(8.))
        .border_1()
        .border_color(p.line)
        .child(item(
            Kind::Intake,
            "inbox",
            L(
                "Downloads: the speed coming in, the queue and what all torrents upload",
                "Загрузки: приём, очередь и отдача всех раздач",
            ),
        ))
        .child(item(
            Kind::Air,
            "radio-tower",
            L(
                "Air · VPN seeding: what goes out through the adapter",
                "Эфир · раздача через VPN: что уходит через адаптер",
            ),
        ))
}

impl HeroView {
    fn tile_drag_over(&mut self, t: Tile, ev: &DragMoveEvent<TileMove>, cx: &mut Context<Self>) {
        let b = ev.bounds;
        let at = ev.event.position;
        if !b.contains(&at) {
            return;
        }
        let after = at.x > b.center().x;
        if self.tile_drop != Some((t, after)) {
            self.tile_drop = Some((t, after));
            cx.notify();
        }
    }

    pub(super) fn drop_tile(&mut self, moved: Tile, cx: &mut Context<Self>) {
        if let Some((target, after)) = self.tile_drop.take()
            && target != moved
        {
            let mode = self.model.read(cx).mode;
            self.model.update(cx, |m, cx| {
                m.edit_layout(|l| l.tablo.move_tile(moved, Some(target), after), cx)
            });
            self.drops += 1;
            self.settled = Some((moved, mode, self.drops));
        }
        cx.notify();
    }

    /// The choices of the chart's span, the current one ticked.
    fn span_items(mut menu: PopupMenu, model: &Entity<AppModel>, now: ChartSpan) -> PopupMenu {
        for span in ChartSpan::ALL {
            let m = model.clone();
            menu = menu.item(
                theme::menu_item(span_name(span))
                    .icon(theme::menu_icon(None, span == now))
                    .checked(span == now)
                    .on_click(move |_, _, cx| {
                        m.update(cx, |m, cx| m.set_chart(ChartAt::Tile, Some(span), cx))
                    }),
            );
        }
        menu
    }

    /// The menu of the button «30 мин ⌄».
    fn span_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let (model, now) = (self.model.clone(), self.model.read(cx).chart_span());
        let menu = PopupMenu::build(window, cx, move |menu, _, _| {
            Self::span_items(menu, &model, now).min_w(px(148.))
        });
        let b = self.span_at.get();
        let at = gpui_kit::point(b.left(), b.bottom() + px(4.));
        self.show_menu(menu, at, window, cx);
        self.span_open = true;
    }

    /// «30 мин ⌄» in the speed tile's title: how much time the chart shows.
    pub(super) fn span_button(&self, span: ChartSpan, p: &Palette, cx: &Context<Self>) -> AnyElement {
        // On paper the first raised ground is the tile's own white.
        let (rest, hover, press) = if p.dark {
            (p.raise, p.raise_2, p.raise_3)
        } else {
            (p.raise_2, p.raise_3, p.raise_3)
        };
        let open = self.span_open;
        let at = self.span_at.clone();
        div()
            .named("hero-span")
            // The title under it drags the tile.
            .occlude()
            .relative()
            .flex_shrink_0()
            .h(theme::fs(20.))
            .pl(px(7.))
            .pr(px(SPAN_REST - 7. - 3. - 12.))
            .rounded(theme::r(6.))
            .row(3.)
            .text_size(theme::fs(11.5))
            .text_color(if open { p.text } else { p.text_2 })
            .bg(if open { hover } else { rest })
            .whitespace_nowrap()
            .cursor_pointer()
            .key_stop()
            .hover(|s| s.bg(hover).text_color(p.text))
            .active(|s| s.bg(press))
            .child(canvas(move |b, _, _| at.set(b), |_, (), _, _| {}).cover())
            .child(span_short(span))
            .child(theme::svg_icon_inherit("chevron-down", 12.))
            // The hint would cover the menu it opens.
            .when(self.menu.is_none(), |d| {
                d.tooltip(tip(L("How much time the chart shows", "За какое время график")))
            })
            .on_click(cx.listener(|this, _, window, cx| this.span_menu(window, cx)))
            .into_any_element()
    }

    /// The menu of a tile's title: hide the tile or the whole row; the speed tile's chooses the
    /// span of its chart too.
    pub(super) fn tile_menu(
        &mut self,
        t: Tile,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (model, now) = (self.model.clone(), self.model.read(cx).chart_span());
        let menu = PopupMenu::build(window, cx, move |mut menu, _, _| {
            let (m1, m2, m3) = (model.clone(), model.clone(), model.clone());
            if t == Tile::Speed {
                menu = menu.item(theme::menu_title(L("Chart for", "График за")));
                menu = Self::span_items(menu, &model, now).separator();
            }
            let blank = || theme::menu_icon(None, false);
            menu.item(theme::menu_title(t.name()))
                .item(
                    theme::menu_item(L("Hide this tile", "Скрыть плитку")).icon(blank()).on_click(
                        move |_, _, cx| {
                            m1.update(cx, |m, cx| m.edit_layout(|l| l.tablo.toggle_tile(t), cx))
                        },
                    ),
                )
                .item(
                    theme::menu_item(L("Hide the row of tiles", "Скрыть ряд плиток")).icon(blank()).on_click(
                        move |_, _, cx| {
                            m2.update(cx, |m, cx| m.edit_layout(|l| l.tablo.hero = false, cx))
                        },
                    ),
                )
                .separator()
                .item(
                    theme::menu_item(L("Layout settings…", "Настроить раскладку…")).icon(blank()).on_click(
                        move |_, _, cx| {
                            m3.update(cx, |m, cx| {
                                m.open_settings(true, Some(SettingsSection::Layout), cx)
                            })
                        },
                    ),
                )
                .min_w(px(220.))
        });
        self.show_menu(menu, at, window, cx);
    }

    /// «Потом: ничего ⌄» of the queue tile: what happens once the queue is done, as a menu of the
    /// four choices with the current one ticked (a click used to step through them, and two
    /// stray clicks left the computer to shut itself down). Sleep, shut down and quit say so in
    /// a toast with «Отменить» (`AppModel::set_after_done`).
    pub(super) fn after_menu(
        &mut self,
        at: Point<Pixels>,
        now: AfterDone,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let model = self.model.clone();
        let menu = PopupMenu::build(window, cx, move |mut menu, _, _| {
            menu = menu.item(theme::menu_title(L("When the queue is done", "Когда очередь скачается")));
            for v in [AfterDone::Nothing, AfterDone::Sleep, AfterDone::Shutdown, AfterDone::Quit] {
                let m = model.clone();
                menu = menu.item(
                    theme::menu_item(after_menu_label(v))
                        .icon(theme::menu_icon(None, v == now))
                        .checked(v == now)
                        .on_click(move |_, _, cx| m.update(cx, |m, cx| m.set_after_done(v, cx))),
                );
            }
            menu.min_w(px(200.))
        });
        self.show_menu(menu, at, window, cx);
    }

    /// Opens a menu built for a tile at `at`; Esc or a pick closes it.
    fn show_menu(
        &mut self,
        menu: Entity<PopupMenu>,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let sub = cx.subscribe_in(&menu, window, |this, _, _: &DismissEvent, _, cx| {
            // It leaves as it was drawn; the subscription goes with it.
            this.menu_gone = this.menu.take().map(|(menu, at, _)| (menu, at));
            this.span_open = false;
            cx.notify();
        });
        let fh = menu.read(cx).focus_handle(cx);
        if self.menu.is_none() {
            self.menu_back = window.focused(cx);
        }
        window.focus(&fh, cx);
        self.menu_gone = None;
        self.span_open = false;
        self.menu = Some((menu, at, sub));
        cx.notify();
    }

    /// The tile's menu, over everything, while it is open and on its way out.
    pub(super) fn menu_layer(&self, menu_v: Option<f32>) -> Option<AnyElement> {
        // The tiles' titles are at the top of the window: the menu always opens downward.
        let live = self
            .menu
            .as_ref()
            .map(|(menu, at, _)| (menu.clone(), *at, true));
        let gone = self.menu_gone.clone().map(|(menu, at)| (menu, at, false));
        menu_v.zip(live.or(gone)).map(|(v, (menu, at, live))| {
            let card = div()
                .relative()
                .debug_selector(|| "hero-menu".into())
                .child(menu)
                // On its way out it is only a picture: a clear sheet over it takes the clicks.
                .when(!live, |d| {
                    d.child(
                        div()
                            .id("hero-menu-gone")
                            .cover()
                            .occlude(),
                    )
                });
            deferred(
                anchored()
                    .position(at)
                    .snap_to_window_with_margin(px(8.))
                    .child(anim::popped(card, v, false)),
            )
            .with_priority(2)
            .into_any_element()
        })
    }

    /// Esc: the app binds it after the kit does, so in a tile's menu it comes here as CloseTop, not
    /// as the menu's own Cancel. Closes the menu the way Cancel would; true when one was open.
    pub(super) fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) -> bool {
        let Some((menu, _, _)) = &self.menu else {
            return false;
        };
        let menu = menu.clone();
        menu.update(cx, |_, cx| cx.emit(DismissEvent));
        let back = self.menu_back.take().unwrap_or_else(|| self.focus.clone());
        window.focus(&back, cx);
        true
    }

    /// A tile in its place in the row: its title is a handle that drags it, the tile under a
    /// dragged one shows where it would land.
    pub(super) fn place_tile(
        &self,
        t: Tile,
        el: AnyElement,
        stretch: bool,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let p = theme::colors(cx);
        let marker = match self.tile_drop {
            Some((target, after)) if target == t => Some(drag::marker(true, p.k).map(|m| {
                if after {
                    m.right(px(-6.))
                } else {
                    m.left(px(-6.))
                }
            })),
            _ => None,
        };
        let handle = div()
            .id(SharedString::from(format!("tile-handle-{t:?}")))
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(handle_h()))
            // Windows has no open hand in GPUI's cursors: the pointing hand says "take me".
            .cursor_pointer()
            .on_drag(TileMove(t), move |_, at, _, cx| {
                drag::Ghost::new(t.name(), Some("grip-vertical"), at, cx)
            })
            .on_mouse_down(
                MouseButton::Right,
                cx.listener(move |this, ev: &MouseDownEvent, window, cx| {
                    this.tile_menu(t, ev.position, window, cx);
                    // The row of tiles takes the focus on a mouse down unless told not to:
                    // the menu keeps it.
                    window.prevent_default();
                }),
            )
            // The hint would cover the menu it explains.
            .when(self.menu.is_none(), |d| {
                d.tooltip(tip(L(
                    "Drag to move the tile · right click to hide it",
                    "Перетащите, чтобы переставить плитку · правый щелчок — скрыть",
                )))
            });
        let wrap = div()
            .id(SharedString::from(format!("tile-slot-{t:?}")))
            .relative()
            .flex()
            .map(|d| {
                if stretch {
                    d.flex_1().min_w(px(TILE_W))
                } else if t == Tile::Speed {
                    d.flex_1().min_w(px(SPEED_MIN))
                } else {
                    d.flex_shrink_0()
                }
            })
            .on_drag_move(
                cx.listener(move |this, ev: &DragMoveEvent<TileMove>, _, cx| {
                    this.tile_drag_over(t, ev, cx)
                }),
            )
            // The speed tile's title has a button of its own: the handle lies under it.
            .map(|d| {
                if t == Tile::Speed {
                    d.child(handle).child(el)
                } else {
                    d.child(el).child(handle)
                }
            })
            .children(marker);
        // The tiles are simply there, at start and when the tab changes (that happens all day
        // long); only a tile the user just dropped rises into its new place.
        match self.settled {
            Some((s, _, n)) if s == t => motion::enter_fade_slide_y(
                wrap,
                SharedString::from(format!("tile-{t:?}-dropped-{n}")),
                motion::RISE,
                motion::MOVE,
            )
            .into_any_element(),
            _ => wrap.into_any_element(),
        }
    }
}
