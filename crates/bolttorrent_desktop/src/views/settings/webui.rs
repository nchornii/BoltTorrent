//! Settings → Access → Web UI: the qBittorrent-compatible Web UI and WebAPI (qBittorrent 5.3's
//! Options → Web UI), as groups of «Группы» rows. The values come from `Backend::webui` when
//! Access opens and go back with `set_webui`; each save says `saved`, so the toast offers
//! «Отменить» (not for a password: it is write-only, kept by the app only as a PBKDF2 hash, or
//! encrypted for the DynDNS service, and there is nothing to put back).
//!
//! In `webui/`: `loads` (reading and saving), `boxes` (the text boxes and their checks).

mod boxes;
mod groups;

use std::rc::Rc;

use gpui_kit::component::input::{InputEvent, Textarea, TextareaState};
use gpui_kit::{
    AppContext as _, Context, Entity, Focusable as _, ParentElement as _,
    StatefulInteractiveElement as _, Styled as _, Subscription, Window, px,
};

use super::{
    SettingsView,
    form::{Form, Look, Record, number},
    advice::{Advice, advices},

    help::Term,
    ui,
};
use crate::theme::Words as _;
use crate::{
    api::{Backend, Call, DynDnsService, WebUiSettings, WebUiView},
    i18n::{L, Lf},
    theme::{self, Palette},
    views::dialogs::{OnPick, select},
};

use boxes::{WebBox, web_precheck};

/// What the page keeps between frames.
#[derive(Default)]
pub(super) struct WebPage {
    pub(super) form: Form<WebBox>,
    headers: Option<Entity<TextareaState>>,
    headers_synced: Option<String>,
    headers_error: Option<String>,
    _headers_sub: Option<Subscription>,
    /// A switch that was not flipped (its id) and what it needs first.
    refused: Option<(&'static str, String)>,
    /// A switch that was refused: the rows under it stay open to fill in, though it is off.
    opened: Option<&'static str>,
}

impl WebPage {
    /// The section opens again: the boxes show the saved values again, without errors.
    pub(super) fn forget(&mut self) {
        self.form.forget();
        self.headers_synced = None;
        self.headers_error = None;
        self.refused = None;
        self.opened = None;
    }
}

/// An on/off field of the Web UI's settings.
type WebFlag = fn(&mut WebUiSettings) -> &mut bool;

impl SettingsView {
    /// A switch of the Web UI, with its changed mark against the real default. A switch the
    /// Web UI would refuse (HTTPS without its files, another web UI without its folder) stays
    /// as it is and says in red what is missing, instead of flipping back with an English
    /// toast; the rows under it open to be filled in.
    #[allow(clippy::too_many_arguments)]
    fn web_switch(
        &mut self,
        id: &'static str,
        flag: WebFlag,
        s: &WebUiSettings,
        title: &str,
        hint: &str,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> ui::Row {
        let refused = self
            .web
            .refused
            .as_ref()
            .filter(|(at, _)| *at == id)
            .map(|(_, e)| e.clone());
        let on = *flag(&mut s.clone());
        let default = *flag(&mut WebUiSettings::default());
        ui::switch_row(id, on, title.to_owned(), p, window, cx)
            .hint(hint.to_owned())
            .error(refused)
            .on_click(cx.listener(move |this, _, _, cx| {
                let Some(view) = &this.web.form.view else { return };
                let mut next = view.settings.clone();
                let to = !*flag(&mut next);
                *flag(&mut next) = to;
                match web_precheck(&next) {
                    Some(e) => {
                        this.web.refused = Some((id, e));
                        this.web.opened = Some(id);
                    }
                    None => {
                        this.web.refused = None;
                        if this.web.opened == Some(id) {
                            this.web.opened = None;
                        }
                        this.save_web(cx, None, move |s| *flag(s) = to);
                    }
                }
                cx.notify();
            }))
            .changed(
                on != default,
                cx.listener(move |this, _, _, cx| {
                    this.web.refused = None;
                    this.save_web(cx, None, move |s| *flag(s) = default)
                }),
            )
    }

    /// What the state of the Web UI means and what to do: from a phone, without a password,
    /// without HTTPS.
    fn web_advice(&self, view: &WebUiView, p: &Palette, cx: &mut Context<Self>) -> Vec<Advice> {
        let (s, st) = (&view.settings, &view.status);
        let mut out = Vec::new();
        if !s.enabled {
            return out;
        }
        if st.listening.is_empty() && st.error.is_some() {
            let port = ui::button("set-web-port-go", None, L("Change the port", "Сменить порт"), p)
                .on_click(cx.listener(|this, _, window, cx| this.web_focus(WebBox::Port, window, cx)));
            out.push(
                Advice::calm(L(
                    "If another program has the port, choose the next one, such as 8081",
                    "Если порт занят другой программой, возьмите следующий, например 8081",
                ))
                .act(port),
            );
            return out;
        }
        let without = s.bypass_local_auth || s.bypass_whitelist_enabled;
        if !view.has_password && !without {
            let set = ui::button("set-web-pass-go", None, L("Set a password", "Задать пароль"), p)
                .on_click(cx.listener(|this, _, window, cx| this.web_focus(WebBox::Pass, window, cx)));
            out.push(
                Advice::warn(L("Nobody can sign in until there is a password", "Пока нет пароля, войти не сможет никто"))
                    .act(set),
            );
        }
        let air_pick = view.addresses.iter().any(|a| a.air && a.address == s.address);
        let only_here = matches!(s.address.as_str(), "127.0.0.1" | "::1");
        if air_pick {
            out.push(Advice::warn(L(
                "It answers through the VPN's adapter. Choose another address below unless that is what you want",
                "Он отвечает через адаптер VPN. Если это не нужно специально, выберите ниже другой адрес",
            )));
        } else if only_here {
            let all = ui::button("set-web-phone", Some("monitor-smartphone"), L("Open to a phone", "Открыть для телефона"), p)
                .on_click(cx.listener(|this, _, _, cx| {
                    ui::touch(L("Who can connect", "Откуда можно подключиться").into());
                    this.save_web(cx, None, |s| s.address = "*".to_owned())
                }));
            out.push(
                Advice::calm(L(
                    "Now it opens on this computer only",
                    "Сейчас он открывается только на этом компьютере",
                ))
                .act(all),
            );
        } else if let Some(ip) = self.phone_address(&s.address) {
            let url = format!("{}://{ip}:{}/", if s.https { "https" } else { "http" }, s.port);
            let said = Lf!(
                "From a phone on the same network: {url}",
                "С\u{a0}телефона в\u{a0}этой\u{a0}же сети: {url}",
            );
            out.push(Advice::calm(said).act(
                ui::button("set-web-phone-copy", Some("copy"), L("Copy the address", "Скопировать адрес"), p)
                    .on_click(cx.listener(move |this, _, _, cx| this.copy(&url, cx))),
            ));
        }
        if view.plain_on_network {
            let forwarded = s.upnp && self.engine(cx).is_some_and(|e| e.intake_upnp);
            out.push(if forwarded {
                Advice::warn(L(
                    "The router opens it to the internet, and the password goes without encryption. Close the port or turn on HTTPS",
                    "Роутер открыл его в\u{a0}интернет, а\u{a0}пароль идёт без шифрования. Закройте порт или включите HTTPS",
                ))
                .act(
                    ui::button("set-web-unforward", None, L("Close the port", "Закрыть порт"), p).on_click(
                        cx.listener(|this, _, _, cx| {
                            ui::touch(L("Forward the port on the router", "Пробрасывать порт на роутере").into());
                            this.save_web(cx, None, |s| s.upnp = false)
                        }),
                    ),
                )
            } else {
                Advice::calm(L(
                    "The password goes without encryption. That is fine at home, but don't open this port to the internet without HTTPS",
                    "Пароль идёт без шифрования. Дома это не\u{a0}страшно, но не\u{a0}открывайте этот порт в\u{a0}интернет без HTTPS",
                ))
            });
        }
        if without {
            out.push(Advice::warn(L(
                "Some addresses need no password, so any program there has full control. You can turn this off below, under Sign-in",
                "С\u{a0}некоторых адресов пускают без пароля, и\u{a0}любая программа оттуда может управлять всем. Это выключается ниже, в\u{a0}части «Вход»",
            )));
        }
        out
    }

    /// The address a phone at home opens: of the home network, never a VPN's.
    fn phone_address(&self, listening: &str) -> Option<String> {
        if listening == "*" {
            return self.home_ip(None);
        }
        let of = self.adapters.as_deref().unwrap_or_default();
        let own = of.iter().find(|a| a.ipv4.as_deref() == Some(listening))?;
        (!own.vpn && !own.air).then(|| listening.to_owned())
    }

    /// Access → Web UI: the server, sign-in, security and dynamic DNS (four groups).
    pub(super) fn webui_groups(
        &mut self,
        p: &Palette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Vec<ui::Group> {
        let head = L("Web UI", "Веб-интерфейс");
        let Some(view) = self.web.form.view.clone() else {
            let row = if self.web.form.failed {
                self.retry_row(
                    "set-web-retry",
                    L(
                        "Couldn't read the Web UI settings",
                        "Не удалось прочитать настройки веб-интерфейса",
                    ),
                    p,
                    cx,
                    |this, cx| this.load_webui(cx),
                )
            } else {
                Self::loading_row("set-web-loading")
            };
            return vec![ui::Group::new(head).row(row)];
        };
        let view = &view;
        vec![
            self.web_server(view, p, window, cx),
            self.web_sign_in(view, p, window, cx),
            self.web_security(view, p, window, cx),
            self.web_dyndns(view, p, window, cx),
        ]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_installed_passes_the_checks() {
        use WebBox::*;
        use crate::views::settings::form::installed_passes;
        installed_passes(&[
            Port, Cert, Key, User, Pass, Whitelist, MaxFail, BanSecs, Timeout, Sessions, Domains, Proxies,
            DynDomain, DynUser, DynPass,
        ]);
    }

    #[test]
    fn a_switch_that_needs_a_field_says_so() {
        let mut s = WebUiSettings {
            enabled: true,
            https: true,
            ..WebUiSettings::default()
        };
        assert!(web_precheck(&s).is_some(), "HTTPS without its files");
        s.cert_path = "C:\\c.pem".into();
        s.key_path = "C:\\k.pem".into();
        assert!(web_precheck(&s).is_none());
        s.alt_webui_enabled = true;
        assert!(
            web_precheck(&s).is_some(),
            "another web UI without its folder"
        );
        s.enabled = false;
        assert!(
            web_precheck(&s).is_none(),
            "nothing is checked while it is off"
        );
    }

    #[test]
    fn reset_puts_the_default_of_one_box_back_and_never_a_password() {
        let d = WebUiSettings::default();
        let mut s = WebUiSettings {
            port: 9090,
            max_sessions: 3,
            dyndns_password: "secret".into(),
            ..WebUiSettings::default()
        };
        WebBox::Port.copy(&mut s, &d);
        assert_eq!(s.port, d.port);
        assert_eq!(s.max_sessions, 3);
        WebBox::DynPass.copy(&mut s, &d);
        assert_eq!(s.dyndns_password, "secret");
    }
}
