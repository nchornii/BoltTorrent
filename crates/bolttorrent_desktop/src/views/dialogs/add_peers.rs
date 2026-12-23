//! Add peers by address (`AddPeersDialog` of components/Overlays.tsx): "ip:port" per line for
//! one torrent; Air's peers are reached through the adapter only.

use std::rc::Rc;

use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::{
    AppContext as _, AsyncApp, Context, Entity, Focusable as _, IntoElement, ParentElement as _,
    Render, StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity, Window, div,
    prelude::FluentBuilder as _, px,
};

use crate::theme::Words as _;
use crate::{
    api::{Kind, Torrent},
    i18n::{L, Lf},
    model::{AppModel, ToastTone},
    theme::{self, glyph},
    views::dialogs::{
        Btn, DialogFocus, Frame, Shown, Size, btn, dialog, field, field_err, hint, input_frame,
    },
};

const PLACEHOLDER: &str = "203.0.113.7:51413\n[2001:db8::1]:6881";

pub struct AddPeersView {
    model: Entity<AppModel>,
    focus: DialogFocus,
    shown: Shown<Torrent>,
    text: Option<Entity<TextareaState>>,
    _sub: Option<Subscription>,
    error: Option<String>,
    /// The torrent the dialog was opened for: a new one empties the box.
    for_hash: Option<String>,
    /// The addresses are on their way to the engine.
    busy: bool,
}

impl AddPeersView {
    pub fn new(model: Entity<AppModel>, cx: &mut Context<Self>) -> Self {
        cx.observe(&model, |_, _, cx| cx.notify()).detach();
        Self {
            model,
            focus: DialogFocus::new(cx),
            shown: Shown::default(),
            text: None,
            _sub: None,
            error: None,
            for_hash: None,
            busy: false,
        }
    }

    fn ensure_text(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Entity<TextareaState> {
        if let Some(t) = &self.text {
            return t.clone();
        }
        let t = cx.new(|cx| {
            TextareaState::new(window, cx)
                .rows(6)
                .placeholder(PLACEHOLDER)
        });
        self._sub = Some(cx.subscribe(&t, |this, _, ev: &InputEvent, cx| match ev {
            InputEvent::Change if this.error.take().is_some() => cx.notify(),
            // Enter starts a new line; Ctrl+Enter adds, as the button does.
            InputEvent::PressEnter {
                secondary: true, ..
            } => this.submit(cx),
            _ => {}
        }));
        self.text = Some(t.clone());
        t
    }

    fn close(&mut self, _: &mut Window, cx: &mut Context<Self>) {
        self.model.update(cx, |m, cx| m.ask_add_peers(None, cx));
    }

    fn submit(&mut self, cx: &mut Context<Self>) {
        let Some(hash) = self.for_hash.clone() else {
            return;
        };
        let text = self
            .text
            .as_ref()
            .map(|t| t.read(cx).value().to_string())
            .unwrap_or_default();
        let lines = split_peers(&text);
        let bad: Vec<&String> = lines.iter().filter(|l| !is_peer_addr(l)).collect();
        if lines.is_empty() || !bad.is_empty() {
            self.error = Some(if lines.is_empty() {
                L(
                    "Enter at least one address, like 1.2.3.4:51413.",
                    "Впишите хотя бы один адрес в виде 1.2.3.4:51413.",
                )
                .to_owned()
            } else {
                let few = bad
                    .iter()
                    .take(3)
                    .map(|s| s.as_str())
                    .collect::<Vec<_>>()
                    .join(", ");
                Lf!(
                    "Not an address: {few}. Use the form 1.2.3.4:51413 or [2001:db8::1]:51413.",
                    "Не похоже на адрес: {few}. Нужен вид 1.2.3.4:51413 или [2001:db8::1]:51413.",
                )
            });
            cx.notify();
            return;
        }
        if self.busy {
            return;
        }
        let model = self.model.clone();
        let air = model.read(cx).kind_of(&hash) == Some(Kind::Air);
        let total = lines.len();
        let task = model.update(cx, |m, cx| {
            let call = m.backend().add_peers(&hash, lines);
            m.act(
                L("Couldn't add peers", "Не удалось добавить пиров"),
                call,
                cx,
            )
        });
        // One request at a time: a second click while the first is on its way sends nothing.
        self.busy = true;
        cx.notify();
        cx.spawn(async move |this: WeakEntity<Self>, cx: &mut AsyncApp| {
            let n = task.await;
            let _ = this.update(cx, |this, cx| {
                this.busy = false;
                cx.notify();
            });
            let Some(n) = n else { return };
            let text = match air {
                true => Lf!(
                    "Peers accepted: {n} of {total}. They connect through the VPN adapter.",
                    "Пиров принято: {n} из {total}. Соединение пойдёт через адаптер VPN.",
                ),
                false => Lf!(
                    "Peers accepted: {n} of {total}.",
                    "Пиров принято: {n} из {total}.",
                ),
            };
            model.update(cx, |m, cx| {
                m.ask_add_peers(None, cx);
                m.say(text, ToastTone::Ok, cx);
            });
        })
        .detach();
    }
}

/// The addresses typed in the box: split at spaces, new lines, commas and semicolons.
pub fn split_peers(text: &str) -> Vec<String> {
    text.split(|c: char| c.is_whitespace() || c == ',' || c == ';')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

/// An IPv4 or bracketed IPv6 address and a non-zero port.
pub fn is_peer_addr(s: &str) -> bool {
    s.parse::<std::net::SocketAddr>()
        .is_ok_and(|addr| addr.port() > 0)
}

impl Render for AddPeersView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let p = theme::colors(cx);
        let m = self.model.read(cx);
        let hash = m.add_peers_for.clone();
        let t = hash.as_deref().and_then(|h| m.torrent(h)).cloned();
        let open = t.is_some();
        let opened = self.focus.sync(open, window, cx);
        let text = self.ensure_text(window, cx);
        if open && (opened || hash != self.for_hash) {
            self.for_hash = hash;
            self.error = None;
            text.update(cx, |s, cx| s.set_value("", window, cx));
            // The cursor waits in the box: an address can be typed or pasted at once.
            super::focus_later(text.focus_handle(cx), window, cx);
        }
        // On its way out it keeps the torrent and the addresses it had.
        let Some((t, at)) = self.shown.tick(t, window, cx) else {
            self.for_hash = None;
            return div().into_any_element();
        };
        let focused = text.focus_handle(cx).contains_focused(window, cx);
        let bad = self.error.is_some();
        let area = input_frame(focused, bad, &p)
            .font_family(theme::font_mono())
            .child(
                Textarea::new(&text)
                    .appearance(false)
                    .bordered(false)
                    .font_family(theme::font_mono())
                    .text(13., 19.)
                    .h(px(6. * 19. + 16.)),
            );
        let mut body = div().col().child(field(
            L("Addresses, one per line", "Адреса, по одному в строке"),
            area,
            &p,
        ));
        body = match &self.error {
            Some(e) => body.child(field_err(e.clone(), &p)),
            None => body.child(hint(
                if t.kind == Kind::Air {
                    L(
                        "Useful when the tracker is silent but you know a peer's address. Connections go only through the VPN adapter.",
                        "Пригодится, если трекер молчит, а адрес пира известен. Подключение идёт только через адаптер VPN.",
                    )
                } else {
                    L(
                        "Useful when the tracker is silent but you know a peer's address.",
                        "Пригодится, если трекер молчит, а адрес пира известен.",
                    )
                },
                &p,
            )),
        };
        let footer = vec![
            btn(
                "ap-cancel",
                Btn::Ghost,
                Size::Md,
                None,
                L("Cancel", "Отмена"),
                false,
                &p,
            )
            .on_click(cx.listener(|this, _, window, cx| this.close(window, cx)))
            .into_any_element(),
            btn(
                "ap-go",
                Btn::Primary,
                Size::Md,
                Some(glyph::ADD_PEER),
                L("Add peers", "Добавить пиров"),
                self.busy,
                &p,
            )
            .when(!self.busy, |b| {
                b.on_click(cx.listener(|this, _, _, cx| this.submit(cx)))
            })
            .into_any_element(),
        ];
        dialog(
            Frame {
                id: "add-peers",
                width: super::FORM_W,
                title: L("Add peers", "Добавить пиров").into(),
                sub: Some(t.name.clone().into()),
                body: body.into_any_element(),
                footer: Some(footer),
                at,
                body_scrolls: false,
            },
            &self.focus.handle,
            &p,
            window,
            cx,
            Rc::new(|this: &mut Self, window, cx| this.close(window, cx)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn peer_addresses() {
        assert!(is_peer_addr("203.0.113.7:51413"));
        assert!(is_peer_addr("[2001:db8::1]:6881"));
        assert!(is_peer_addr("[2001:DB8::1]:6881"));
        assert!(!is_peer_addr("203.0.113.7"));
        assert!(!is_peer_addr("host.example:80"));
        assert!(!is_peer_addr("1.2.3.4:123456"));
        assert!(!is_peer_addr("[]:80"));
        assert_eq!(
            split_peers("1.2.3.4:1, 5.6.7.8:2;\n [::1]:3 "),
            vec!["1.2.3.4:1", "5.6.7.8:2", "[::1]:3"]
        );
    }
}
