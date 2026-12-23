//! The lock (qBittorrent's "Lock qBittorrent", here Ctrl+Alt+L): the whole window is covered
//! by a plain page with a password box; nothing of the list shows until the password matches
//! the hash kept in the settings (`bolttorrent_services::behaviour`). Seeding and downloading go
//! on underneath.

use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, FontWeight, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, StatefulInteractiveElement as _, Styled as _,
    Subscription, Window, div, prelude::FluentBuilder as _, px,
};

use crate::theme::Words as _;
use crate::{
    brand,
    chrome::Corners as _,
    i18n::L,
    model::AppModel,
    theme,
    views::{
        dialogs::{Btn, Size, btn, field_err, input_frame},
        session_ctl::{self, Held},
    },
};

pub struct LockView {
    model: Entity<AppModel>,
    input: Option<Entity<InputState>>,
    _sub: Option<Subscription>,
    error: Option<String>,
    /// The lock was on last frame: the box takes the focus when it comes.
    was_locked: bool,
    /// The page's own focus: Tab goes round the page and never to the window under it.
    page: gpui_kit::FocusHandle,
}

impl LockView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            input: None,
            _sub: None,
            error: None,
            was_locked: false,
            page: cx.focus_handle().tab_stop(false),
        }
    }

    fn ensure_input(&mut self, window: &mut Window, cx: &mut Context<Self>) -> Entity<InputState> {
        if let Some(i) = &self.input {
            return i.clone();
        }
        let i = cx.new(|cx| {
            InputState::new(window, cx)
                .masked(true)
                .placeholder(L("Password", "Пароль"))
        });
        self._sub = Some(cx.subscribe(&i, |this, _, ev: &InputEvent, cx| match ev {
            InputEvent::PressEnter { .. } => this.unlock(cx),
            InputEvent::Change if this.error.take().is_some() => cx.notify(),
            _ => {}
        }));
        self.input = Some(i.clone());
        i
    }

    fn unlock(&mut self, cx: &mut Context<Self>) {
        let Some(input) = self.input.clone() else {
            return;
        };
        let typed = input.read(cx).value().to_string();
        // Locked since the last run, and the settings are not read yet: nothing to check with.
        let Some(hash) = self
            .model
            .read(cx)
            .app
            .as_ref()
            .map(|a| a.behaviour.lock_hash.clone())
        else {
            return;
        };
        let ok = match &hash {
            Some(h) => bolttorrent_services::behaviour::verify_password(h, &typed),
            // The password was taken away meanwhile: nothing to keep the lock on.
            None => true,
        };
        if ok {
            self.error = None;
            self.model
                .update(cx, |m, cx| session_ctl::set_locked(m, false, cx));
        } else {
            self.error = Some(
                L(
                    "Wrong password. Try again.",
                    "Пароль не подошёл. Попробуйте ещё раз.",
                )
                .to_owned(),
            );
            cx.notify();
        }
    }
}

impl Render for LockView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let locked = self.model.read(cx).win.locked;
        let input = self.ensure_input(window, cx);
        if locked != self.was_locked {
            self.was_locked = locked;
            // Every lock starts with an empty box; the typed password never stays in it.
            self.error = None;
            input.update(cx, |s, cx| {
                s.set_value("", window, cx);
                // The box was made when the window opened: the language may be another by now.
                s.set_placeholder(L("Password", "Пароль"), window, cx);
            });
            if locked {
                let f = input.read(cx).focus_handle(cx);
                window.defer(cx, move |window, cx| window.focus(&f, cx));
            }
        }
        if !locked {
            return div().into_any_element();
        }
        // The keys belong to the password, whatever a view under the page made of the focus.
        if !input.read(cx).focus_handle(cx).is_focused(window)
            && !self.page.contains_focused(window, cx)
        {
            let f = input.read(cx).focus_handle(cx);
            window.defer(cx, move |window, cx| window.focus(&f, cx));
        }
        let held = &self.model.read(cx).win.held;
        let quits = held.contains(&Held::Quit);
        let waits = held.iter().any(|h| *h != Held::Quit);
        let p = theme::colors(cx);
        let focused = input.read(cx).focus_handle(cx).is_focused(window);
        let bad = self.error.is_some();
        let card = div()
            .w(px(360.))
            .max_w_full()
            .col()
            .items_center()
            .gap(px(14.))
            .child(brand::tile(44.))
            .child(
                div()
                    .font_family(theme::font_display())
                    .text_size(theme::fs(20.))
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(p.text)
                    .child(L("BoltTorrent is locked", "BoltTorrent заблокирован")),
            )
            .child(
                div()
                    .text_center()
                    .text(13., 18.)
                    .text_color(p.text_2)
                    .child(div().child(L(
                        "Downloads and seeding go on.",
                        "Загрузка и раздача продолжаются.",
                    )))
                    .child(div().child(L(
                        "Enter the password to open the window.",
                        "Введите пароль, чтобы открыть окно.",
                    )))
                    .when(waits, |d| {
                        d.child(div().child(L(
                            "What you opened waits for the password.",
                            "То, что вы открыли, ждёт пароля.",
                        )))
                    })
                    .when(quits, |d| {
                        d.child(div().child(L(
                            "To quit, enter the password first.",
                            "Чтобы выйти, сначала введите пароль.",
                        )))
                    }),
            )
            .child(
                div()
                    .w_full()
                    .row(8.)
                    .child(
                        input_frame(focused, bad, &p).rest().child(
                            Input::new(&input)
                                .appearance(false)
                                .bordered(false)
                                .mask_toggle()
                                .h(px(34.))
                                .text_size(theme::fs(14.)),
                        ),
                    )
                    .child(
                        btn(
                            "lock-unlock",
                            Btn::Primary,
                            Size::Md,
                            None,
                            L("Unlock", "Открыть"),
                            false,
                            &p,
                        )
                        .h(px(36.))
                        .on_click(cx.listener(|this, _, _, cx| this.unlock(cx))),
                    ),
            )
            .children(self.error.clone().map(|e| field_err(e, &p)))
            // The usual reason a right password does not fit.
            .when(window.capslock().on, |d| {
                d.child(
                    div()
                        .row(6.)
                        .text_size(theme::fs(12.))
                        .text_color(p.text_2)
                        .child(theme::svg_icon("info", 12., p.text_2))
                        .child(L("Caps Lock is on", "Включён Caps Lock")),
                )
            });
        // The window stays a window under the lock: it can be dragged by its top and keeps
        // Windows' minimize, maximize and close (close hides it to the tray, as always); the
        // title bar itself, with its tabs and counts, stays covered.
        let top = div()
            .absolute()
            .top_0()
            .left_0()
            .right_0()
            .h(px(theme::size::title_bar()))
            .flex()
            .child(
                div()
                    .id("lock-drag")
                    .flex_1()
                    .h_full()
                    .map(|d| crate::chrome::drag(d, window, cx)),
            )
            .child(crate::chrome::buttons(&p, window.is_maximized()));
        let page = div()
            .id("lock-screen")
            .cover()
            .occlude()
            // Esc in the password box changes nothing under the lock (it used to close the
            // drawer or drop the selection of the hidden window).
            .on_action(cx.listener(|_, _: &crate::app::CloseTop, _, _| {}))
            // Enter on the page itself (a click beside the box took the focus there) tries the
            // password too, as Enter in the box does.
            .on_key_down(cx.listener(|this, e: &gpui_kit::KeyDownEvent, window, cx| {
                let k = &e.keystroke;
                if k.key == "enter" && !k.modifiers.modified() && this.page.is_focused(window) {
                    cx.stop_propagation();
                    this.unlock(cx);
                }
            }))
            .bg(p.window_bg())
            .window_corners(window)
            .middle()
            .p(px(24.))
            .child(card)
            .child(top);
        // Tab goes round the page's own box: it used to reach the list's search box under the
        // lock, where the keys went on unseen.
        gpui_kit::base::FocusTrapElement::focus_trap(page, "lock-screen", &self.page)
            .into_any_element()
    }
}
